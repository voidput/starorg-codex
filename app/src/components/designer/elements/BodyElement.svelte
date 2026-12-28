<script lang="ts">
  /**
   * `body`: a plain figure, seen from behind (your left on the left), each part toned by the
   * injury Game.log last reported for it, its tier on it ("T1"), so the word says it and never the
   * colour alone (drawn too small for the tiers, the injured parts are listed as words under it, whole
   * rows only, the rest counted). The figure scales to fit its box.
   * Its source is fixed (lib/designer/body.ts); a part with nothing reported keeps
   * the quiet outline. Without its data the outline stays and the words under it say why, the
   * switch to turn on included.
   */
  import type { BodyEl } from '@/lib/designer/panel';
  import type { TelemetrySignals } from '@/lib/contract/telemetry';
  import { BODY_LINE, BODY_PARTS, bodyOf, bodySpoken, fitBodyLines, partWords, type BodyPart, type PartInjury } from '@/lib/designer/body';
  import { MISSING_WORD, whyMissing } from '@/lib/designer/values';

  let { el, values, labelPx = 14 }: { el: BodyEl; values: TelemetrySignals | null; labelPx?: number } = $props();
  let w = $state(0);
  let h = $state(0);
  const b = $derived(bodyOf(values));
  const hurt = (p: BodyPart): PartInjury | undefined => (b.t === 'body' ? b.parts[p] : undefined);

  /** The figure's own drawing on a 100 by 212 grid: chamfered tactical silhouette, six injury zones. */
  const SHAPES: Readonly<Record<BodyPart, { d: string; at: [number, number] }>> = {
    head: { d: 'M42 6 L58 6 L63 12 L63 26 L57 32 L43 32 L37 26 L37 12 Z', at: [50, 19] },
    torso: { d: 'M33 38 L67 38 L72 46 L68 96 L61 103 L39 103 L32 96 L28 46 Z', at: [50, 72] },
    left_arm: { d: 'M17 42 L25 42 L24 102 L16 102 L12 95 L13 48 Z', at: [19, 72] },
    right_arm: { d: 'M75 42 L83 42 L87 48 L88 95 L84 102 L76 102 Z', at: [81, 72] },
    left_leg: { d: 'M34 108 L48 108 L47 192 L40 198 L33 192 L32 118 Z', at: [40, 152] },
    right_leg: { d: 'M52 108 L66 108 L68 118 L67 192 L60 198 L53 192 Z', at: [60, 152] },
  };
  const VB_W = 100;
  const VB_H = 212;

  /** Words under the figure: why there is nothing, a part it cannot draw, parts the words left out. */
  type Line = { text: string; tone?: string; why?: string };
  const baseLines = $derived.by((): Line[] => {
    if (b.t === 'missing') {
      const why = whyMissing(b.r);
      return [{ text: b.r.t === 'needs_log' ? MISSING_WORD.needs_log : why, why: b.r.t === 'needs_log' ? 'Turn on "Read Game.log events" in Settings > Add-ons > Live telemetry' : why }];
    }
    const out: Line[] = [];
    if (b.other) out.push({ text: b.other.tier === null ? 'Other part' : `Other T${b.other.tier}`, tone: b.other.look });
    if (b.unnamed) out.push({ text: `+${b.unnamed} not named` });
    if (!out.length && !BODY_PARTS.some((p) => b.parts[p])) out.push({ text: 'No injury reported' });
    return out;
  });
  const rowPx = $derived(Math.max(11, Math.min(labelPx, 18)));
  /** The words' height, the grid's 4 px gap included. */
  const capOf = (n: number): number => (n ? n * rowPx * BODY_LINE + 4 : 0);
  const scaleOf = (n: number): number => Math.max(0, Math.min((h - capOf(n)) / VB_H, w / VB_W));
  const tierPx = 13;
  const tierFits = (scale: number): boolean => tierPx * scale >= 9;
  /** Too small for the tier on each part: the injured parts as words too, so the colour is never alone. */
  const wanted: Line[] = $derived(tierFits(scaleOf(baseLines.length)) ? baseLines : [...partWords(b).map((p) => ({ text: p.text, tone: p.look })), ...baseLines]);
  /** Whole rows only: what does not fit is counted ("+2 more"), never cut (body.ts `fitBodyLines`). */
  const lines: Line[] = $derived(fitBodyLines(wanted, h, rowPx, (n) => ({ text: `+${n} more` })));
  const s = $derived(scaleOf(lines.length));
  const showTier = $derived(tierFits(s));
  const showSides = $derived(10 * s >= 9);
  const spoken = $derived(bodySpoken(b));
</script>

<div class="cp-doll" data-size={el.size} bind:clientWidth={w} bind:clientHeight={h}>
  <span class="cp-sr">{spoken}</span>
  {#if s > 0}
    <svg width={VB_W * s} height={VB_H * s} viewBox="0 0 {VB_W} {VB_H}" aria-hidden="true">
      <line class="cp-doll-axis" x1="50" y1="4" x2="50" y2="202" />
      {#each BODY_PARTS as p (p)}
        {@const i = hurt(p)}
        <path class="cp-doll-part" data-part={p} data-tone={i?.look} data-gone={b.t === 'missing' || undefined} d={SHAPES[p].d} />
      {/each}
      <line class="cp-doll-seam" x1="34" y1="54" x2="66" y2="54" />
      {#if showTier}
        {#each BODY_PARTS as p (p)}
          {@const i = hurt(p)}
          {#if i}<text class="cp-doll-tier" data-tone={i.look} x={SHAPES[p].at[0]} y={SHAPES[p].at[1]} font-size={tierPx} text-anchor="middle" dominant-baseline="central">{i.tier === null ? '!' : `T${i.tier}`}</text>{/if}
        {/each}
      {/if}
      {#if showSides}
        <text class="cp-doll-side" x="41" y="206" font-size="10" text-anchor="middle" dominant-baseline="central">L</text>
        <text class="cp-doll-side" x="59" y="206" font-size="10" text-anchor="middle" dominant-baseline="central">R</text>
      {/if}
    </svg>
  {/if}
  {#if lines.length}
    <span class="cp-doll-words" aria-hidden="true" style:font-size="{rowPx}px">
      {#each lines as l, i (i)}
        <span class="cp-doll-word" data-tone={l.tone} title={l.why}>{l.text}</span>
      {/each}
    </span>
  {/if}
</div>
