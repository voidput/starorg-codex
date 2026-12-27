<script lang="ts">
  /**
   * `dial`: a round instrument: a needle over ticks, the parts of the scale its tones colour, limits
   * as thick marks, the peak as a hollow pointer. A value past an end holds the needle there; the
   * figure is always the real one. Too small a cell shows the figure with its name.
   */
  import type { DialEl, Tone } from '@/lib/designer/panel';
  import type { SignalDef } from '@/lib/designer/signals';
  import type { TelemetrySignals } from '@/lib/contract/telemetry';
  import { arcPath } from '@/lib/overlay/graphic';
  import { DIAL_SWEEP, dialAngle, marksOn, scaleOf, ticksOf, toneBands } from '@/lib/designer/instruments';
  import { readoutFit, textWidth, wordPx } from '@/lib/designer/fit';
  import { TONE_WORD, isMissing, readSignal, readingText, unitOf, type Reading } from '@/lib/designer/values';
  import { signalWords } from '@/lib/designer/catalog';
  import { inUtc } from '@/lib/designer/zone';
  import MissingFace from './MissingFace.svelte';
  import FigureText from './FigureText.svelte';

  let { el, r, def, tone, wrong = false, values, now, labelPx = 14, valuePx = 18, wide = 1 }: { el: DialEl; r: Reading; def: SignalDef | undefined; tone: Tone | null; wrong?: boolean; values: TelemetrySignals | null; now: number; labelPx?: number; valuePx?: number; wide?: number } = $props();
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

  const band = $derived(Math.max(4, R * 0.09));
  const tickPx = $derived(Math.min(Math.max(Math.min(labelPx, R * 0.11), R * 0.075, 11), R * 0.14));
  const showNumbers = $derived(tickPx >= 11);
  const short = (x: number) => {
    const s = def?.kind.t === 'number' && def.kind.unit === 'ratio' ? x * 100 : x;
    return Math.abs(s) >= 1e6 ? `${Number((s / 1e6).toPrecision(3))}M` : Math.abs(s) >= 10_000 ? `${Number((s / 1000).toPrecision(3))}k` : String(Number(s.toPrecision(4))).replace('-', '\u2212');
  };
  const ticks = $derived(ticksOf(lo, hi, showNumbers ? Math.max(3, Math.min(8, Math.floor(R / (tickPx * 1.5)))) : 6));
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
  const figPx = $derived(Math.min(Math.max(valuePx * 1.2, R * 0.2), R * 0.34, boxW / wide / textWidth(text.length + (unit ? unit.length * 0.5 + 0.6 : 0), 1) / 1.06));
  const namePx = $derived(wordPx(name.length, (R * 1.3) / wide, Math.min(Math.max(labelPx, R * 0.085), Math.max(11, R * 0.17))));
  const plain = $derived(readoutFit({ w, h, label: name, value: text || '\u2013', unit, toneWord: '', labelPx, valuePx, row: false, wide }));
</script>

<div class="cp-dial" data-tone={tone ?? undefined} bind:clientWidth={w} bind:clientHeight={h}>
  <span class="cp-sr">{name}: {v === null ? '' : `${text} ${unit}`}{word ? `, ${word}` : ''}{peak !== null ? `, peak ${readingText(peakR!, def, { format, now, utc })}` : ''}, scale {short(lo)} to {short(hi)}</span>
  {#if small || !w}
    <span class="cp-dial-plain">
      {#if plain.label}<span class="cp-label" aria-hidden="true" style:font-size="{plain.labelPx}px">{name}</span>{/if}
      {#if v === null}<MissingFace r={isMissing(r) ? r : { t: 'bad' }} wrong={wrong || !isMissing(r)} />{:else}<span class="cp-value" aria-hidden="true" style:font-size="{plain.valuePx}px"><FigureText {text} {unit} showUnit={plain.unit} /></span>{/if}
    </span>
  {:else}
    <svg width={w} height={h} aria-hidden="true">
      <!-- The face: a recessed well under the scale, closed across its open foot, its edge a hairline. -->
      <path class="cp-dial-face" d="{arc(lo, hi, R - band)} Z" />
      <path class="cp-dial-rim" d={arc(lo, hi, R - band / 2)} stroke-width={band} />
      {#each toneBands(el.tones, lo, hi) as b, i (i)}<path class="cp-dial-band" data-tone={b.tone} d={arc(b.from, b.to, R - band / 2)} stroke-width={band} />{/each}
      {#each ticks.minor as t (t)}<line class="cp-dial-minor" {...line(t, R - band, R - band - R * 0.05)} />{/each}
      {#each ticks.major as t (t)}<line class="cp-dial-major" {...line(t, R - band, R - band - R * 0.1)} />{/each}
      {#if showNumbers}
        {#each ticks.major as t (t)}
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
    {#if v !== null}
      <span class="cp-needle" aria-hidden="true" style:left="{cx - R}px" style:top="{cy - R}px" style:width="{2 * R}px" style:height="{2 * R}px" style:transform="rotate({dialAngle(v, lo, hi).toFixed(1)}deg)">
        <svg viewBox="{-R} {-R} {2 * R} {2 * R}" width={2 * R} height={2 * R}>
          <!-- Two-tone: a lit side and a shaded side, so it reads as a blade; a short counterweight behind the hub. -->
          <path class="cp-needle-tail" d="M{-R * 0.03} 0 L{-R * 0.042} {R * 0.16} L{R * 0.042} {R * 0.16} L{R * 0.03} 0 Z" />
          <path class="cp-needle-lit" d="M{-R * 0.035} {R * 0.02} L{-R * 0.012} {-(R - band - R * 0.03)} L0 {-(R - band - R * 0.03)} L0 {R * 0.02} Z" />
          <path class="cp-needle-shade" d="M0 {R * 0.02} L0 {-(R - band - R * 0.03)} L{R * 0.012} {-(R - band - R * 0.03)} L{R * 0.035} {R * 0.02} Z" />
          <!-- A ringed hub: the tone's ring round a dark cap with a bright pin. -->
          <circle class="cp-hub" cx="0" cy="0" r={R * 0.08} />
          <circle class="cp-hub-pin" cx="0" cy="0" r={R * 0.028} />
        </svg>
      </span>
    {/if}
    <span class="cp-dial-words" id="{uid}-w" aria-hidden="true" style:top="{cy + R * 0.2}px" style:width="{R * 1.5}px" style:left="{cx - R * 0.75}px">
      {#if v === null}<MissingFace r={isMissing(r) ? r : { t: 'bad' }} wrong={wrong || !isMissing(r)} />{:else}<span class="cp-value" style:font-size="{figPx}px"><FigureText {text} {unit} /></span>{/if}
      <span class="cp-label" style:font-size="{namePx}px">{name}</span>
    </span>
  {/if}
</div>
