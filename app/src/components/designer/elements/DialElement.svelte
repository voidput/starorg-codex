<script lang="ts">
  /**
   * `dial`: a round instrument: a needle over ticks, the parts of the scale its tones colour, limits
   * as thick marks, the peak as a hollow pointer. A value past an end holds the needle there; the
   * figure is always the real one. Too small a cell shows the figure with its name.
   */
  import type { DialEl, Tone } from '@/lib/designer/panel';
  import type { SignalDef } from '@/lib/designer/signals';
  import type { TelemetrySignals } from '@/lib/contract/telemetry';
  import { arcPath } from '@/lib/overlay/arcs';
  import { DIAL_SWEEP, dialAngle, marksOn, scaleOf, ticksOf, toneBands } from '@/lib/designer/instruments';
  import { readoutFit, textWidth, wordPx } from '@/lib/designer/fit';
  import { TONE_WORD, isMissing, readSignal, readingText, unitOf, type Reading } from '@/lib/designer/values';
  import { signalWords } from '@/lib/designer/signalWords';
  import { inUtc } from '@/lib/designer/zone';
  import { scalePart, tipPart, type Instrument, type Round } from '@/lib/designer/instrumentStyle';
  import MissingFace from './MissingFace.svelte';
  import FigureText from './FigureText.svelte';

  let { el, r, def, tone, wrong = false, values, now, labelPx = 14, valuePx = 18, wide = 1, instrument = 'classic' }: { el: DialEl; r: Reading; def: SignalDef | undefined; tone: Tone | null; wrong?: boolean; values: TelemetrySignals | null; now: number; labelPx?: number; valuePx?: number; wide?: number; instrument?: Instrument } = $props();
  const utc = inUtc();
  let w = $state(0);
  let h = $state(0);
  const uid = $props.id();
  const DROP = Math.cos(((360 - DIAL_SWEEP) / 2) * (Math.PI / 180));
  const R = $derived(Math.max(0, Math.min(w / 2, h / (1 + DROP)) - 2));
  const cx = $derived(w / 2);
  const cy = $derived((h - R * (1 + DROP)) / 2 + R);
  const small = $derived(R < 42);
  const [lo, hi] = $derived(scaleOf(def, el.min, el.max));
  const v = $derived(r.t === 'number' && !wrong ? r.v : null);
  const peakR = $derived(el.peak ? readSignal(values, el.peak) : null);
  const peak = $derived(peakR?.t === 'number' ? peakR.v : null);
  const format = $derived(el.format ?? (el.unit && def?.kind.t === 'number' && def.kind.unit === 'm' ? 'int' : undefined));
  const unit = $derived(el.unit ?? unitOf(def, format));
  const text = $derived(v === null ? '' : readingText(r, def, { format, now, utc }));
  const name = $derived(el.label ?? signalWords(el.signal));
  const word = $derived(tone && tone !== 'dim' ? TONE_WORD[tone] : '');

  /** The look's own form of the scale; `classic` and `needle` keep the needle over ticks, `needle` on a finer rim. */
  const styled = $derived(instrument !== 'classic' && instrument !== 'needle');
  const share = $derived(Math.min(1, Math.max(0, ((v ?? lo) - lo) / (hi - lo))));
  const band = $derived(styled ? Math.max(7, R * 0.2) : instrument === 'needle' ? Math.max(2.5, R * 0.045) : Math.max(4, R * 0.09));
  const round = $derived<Round>({ cx, cy, r: R, t: band, start: -DIAL_SWEEP / 2, sweep: DIAL_SWEEP });
  const u = (x: number) => Math.min(1, Math.max(0, (x - lo) / (hi - lo)));
  const tickPx = $derived(Math.min(Math.max(Math.min(labelPx, R * 0.11), R * 0.075, 11), R * 0.14));
  const showNumbers = $derived(tickPx >= 11);
  const short = (x: number) => {
    const s = def?.kind.t === 'number' && def.kind.unit === 'ratio' ? x * 100 : x;
    return Math.abs(s) >= 1e6 ? `${Number((s / 1e6).toPrecision(3))}M` : Math.abs(s) >= 10_000 ? `${Number((s / 1000).toPrecision(3))}k` : String(Number(s.toPrecision(4))).replace('-', '\u2212');
  };
  const ticks = $derived(styled ? { major: [lo, hi], minor: [] } : ticksOf(lo, hi, showNumbers ? Math.max(3, Math.min(8, Math.floor(R / (tickPx * 1.5)))) : 6));
  const at = (x: number, rad: number): [number, number] => {
    const a = ((dialAngle(x, lo, hi) - 90) * Math.PI) / 180;
    return [cx + rad * Math.cos(a), cy + rad * Math.sin(a)];
  };
  const line = (x: number, r1: number, r2: number) => {
    const [p, q] = [at(x, r1), at(x, r2)];
    return { x1: p[0], y1: p[1], x2: q[0], y2: q[1] };
  };
  const arc = (from: number, to: number, rad: number) => arcPath(cx, cy, rad, dialAngle(from, lo, hi), dialAngle(to, lo, hi));
  /** Where a number sits: inside its tick by its own half width or height, so neither touches. */
  const numberAt = (x: number): [number, number] => {
    const a = (dialAngle(x, lo, hi) * Math.PI) / 180;
    const half = (textWidth(short(x).length, tickPx) * wide) / 2;
    return at(x, R - band - R * 0.1 - tickPx * 0.35 - Math.abs(Math.sin(a)) * half - Math.abs(Math.cos(a)) * tickPx * 0.45);
  };

  // The figure under the hub, the name under it, in the open quarter.
  // Held by the width between the first and the last number of the scale, which end beside it.
  const boxW = $derived.by(() => {
    const most = R * (wide < 1 ? 0.94 : 1.16);
    if (!showNumbers) return most;
    const half = (x: number) => Math.abs(numberAt(x)[0] - cx) - (textWidth(short(x).length, tickPx) * wide) / 2 - tickPx * 0.3;
    // Near the ends only: a number up the side is above the figure.
    const beside = ticks.major.filter((t) => Math.abs(numberAt(t)[1] - (cy + R * 0.34)) < R * 0.24);
    return Math.max(R * 0.62, Math.min(most, ...beside.map((t) => 2 * half(t))));
  });
  /** In a form without a needle the figure stands in the middle, as large as the open face lets it. */
  const formPx = $derived(Math.min(R * 0.62, ((R - band) * 1.62) / wide / textWidth(Math.max(2, text.length), 1)));
  const figPx = $derived(styled ? formPx : Math.min(Math.max(valuePx * 1.2, R * 0.2), R * 0.34, boxW / wide / textWidth(text.length + (unit ? unit.length * 0.5 + 0.6 : 0), 1) / 1.06));
  const namePx = $derived(wordPx(name.length, (R * 1.3) / wide, Math.min(Math.max(labelPx, R * 0.085), Math.max(11, R * 0.17))));
  const plain = $derived(readoutFit({ w, h, label: name, value: text || '\u2013', unit, toneWord: '', labelPx, valuePx, row: false, wide }));
</script>

<div class="cp-dial" data-tone={tone ?? undefined} bind:clientWidth={w} bind:clientHeight={h}>
  <span class="cp-sr">{name}: {v === null ? '' : `${text} ${unit}`}{word ? `, ${word}` : ''}{peak !== null ? `, peak ${readingText(peakR!, def, { format, now, utc })}` : ''}, scale {short(lo)} to {short(hi)}</span>
  {#if small || !w}
    <span class="cp-dial-plain" data-unnamed={name && !plain.label ? name : undefined}>
      {#if plain.label}<span class="cp-label" aria-hidden="true" style:font-size="{plain.labelPx}px" style:white-space={plain.lines === 2 ? 'normal' : undefined}>{name}</span>{/if}
      {#if v === null}<MissingFace r={isMissing(r) ? r : { t: 'bad' }} wrong={wrong || !isMissing(r)} />{:else}<span class="cp-value" aria-hidden="true" style:font-size="{plain.valuePx}px"><FigureText {text} {unit} showUnit={plain.unit} /></span>{/if}
    </span>
  {:else}
    <svg width={w} height={h} aria-hidden="true">
      <circle class="cp-dial-well" {cx} {cy} r={R - band * 0.25} />
      {#if styled}
        {@const track = scalePart(instrument, round, 0, 1)}
        <path class="cp-form" data-line={track.w ? '' : undefined} data-round={track.round || undefined} d={track.d} stroke-width={track.w || undefined} />
        {#each toneBands(el.tones, lo, hi) as b, i (i)}{@const z = scalePart(instrument, round, u(b.from), u(b.to))}<path class="cp-form" data-zone data-tone={b.tone} data-line={z.w ? '' : undefined} d={z.d} stroke-width={z.w || undefined} />{/each}
        {#if v !== null && share > 0}
          {@const lit = scalePart(instrument, round, 0, share)}
          {@const tip = tipPart(instrument, round, share)}
          <path class="cp-form" data-lit data-tone={tone ?? undefined} data-line={lit.w ? '' : undefined} data-round={lit.round || undefined} d={lit.d} stroke-width={lit.w || undefined} />
          {#if tip.d}<path class="cp-form-tip" data-line={tip.w ? '' : undefined} d={tip.d} stroke-width={tip.w || undefined} />{/if}
        {/if}
      {:else}
      <path class="cp-dial-rim" d={arc(lo, hi, R - band / 2)} stroke-width={band} />
      {#each toneBands(el.tones, lo, hi) as b, i (i)}<path class="cp-dial-band" data-tone={b.tone} d={arc(b.from, b.to, R - band / 2)} stroke-width={band} />{/each}
      {/if}
      {#each ticks.minor as t (t)}<line class="cp-dial-minor" {...line(t, R - band, R - band - R * 0.05)} />{/each}
      {#each styled ? [] : ticks.major as t (t)}<line class="cp-dial-major" {...line(t, R - band, R - band - R * 0.1)} />{/each}
      {#if showNumbers}
        {#each styled ? [] : ticks.major as t (t)}
          {@const p = numberAt(t)}
          <text class="cp-dial-number" x={p[0]} y={p[1]} font-size={tickPx} text-anchor="middle" dominant-baseline="central">{short(t)}</text>
        {/each}
      {/if}
      {#each marksOn(el.marks, lo, hi) as m, i (i)}<line class="cp-dial-mark" data-tone={m.tone ?? undefined} {...line(m.at, R, R - band - R * 0.13)} stroke-width={Math.max(3, R * 0.035)} />{/each}
      {#if peak !== null}
        <path class="cp-dial-peak" d="M0 {-(R - band * 1.35)} l{-band * 0.62} {-band * 1.35} h{band * 1.24} Z" transform="translate({cx} {cy}) rotate({dialAngle(peak, lo, hi)})" />
      {/if}
    </svg>
    <!-- The needle and its hub are a box of their own: it turns without the dial being painted again. -->
    {#if v !== null && !styled}
      <span class="cp-needle" aria-hidden="true" style:left="{cx - R}px" style:top="{cy - R}px" style:width="{2 * R}px" style:height="{2 * R}px" style:transform="rotate({dialAngle(v, lo, hi).toFixed(1)}deg)">
        <svg viewBox="{-R} {-R} {2 * R} {2 * R}" width={2 * R} height={2 * R}>
          <path d="M{-R * 0.035} {R * 0.13} L{-R * 0.012} {-(R - band - R * 0.03)} L{R * 0.012} {-(R - band - R * 0.03)} L{R * 0.035} {R * 0.13} Z" />
          <line class="cp-needle-core" x1="0" y1={R * 0.08} x2="0" y2={-(R - band - R * 0.04)} />
          <circle class="cp-hub" cx="0" cy="0" r={R * 0.085} />
          <circle class="cp-hub-core" cx="0" cy="0" r={R * 0.028} />
        </svg>
      </span>
    {/if}
    <span class="cp-dial-words" data-form={styled || undefined} id="{uid}-w" aria-hidden="true" style:top="{styled ? cy : Math.min(cy + R * 0.2, h - (v === null ? 0 : figPx * 1.12) - namePx * 1.14 - (word ? 14 : 0))}px" style:width="{R * 1.5}px" style:left="{cx - R * 0.75}px">
      {#if v === null}<MissingFace r={isMissing(r) ? r : { t: 'bad' }} wrong={wrong || !isMissing(r)} />{:else}<span class="cp-value" style:font-size="{figPx}px"><FigureText {text} {unit} showUnit={!styled} /></span>{/if}
      {#if styled && unit && v !== null}<span class="cp-dial-unit" style:font-size="{Math.max(11, namePx * 0.9)}px">{unit}</span>{/if}
      <span class="cp-label" style:font-size="{namePx}px">{name}</span>
      {#if word}<span class="cp-tone-word">{word}</span>{/if}
    </span>
  {/if}
</div>
