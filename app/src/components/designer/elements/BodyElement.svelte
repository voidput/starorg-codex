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

  /**
   * The figure's own drawing on a 100 by 212 grid: head, torso, two arms, two legs, a gap between
   * each, every part a plate with chamfered corners. Joint hairlines (shoulder and elbow, waist,
   * knee) are cut across the plates in the surface's colour, away from where a tier is written.
   */
  const SHAPES: Readonly<Record<BodyPart, { d: string; at: [number, number] }>> = {
    head: { d: 'M44.5 6 H55.5 L62 12.5 V25.5 L55.5 32 H44.5 L38 25.5 V12.5 Z', at: [50, 19] },
    torso: { d: 'M35 38 H65 L72 45 L68.5 94 L62.5 100 H37.5 L31.5 94 L28 45 Z', at: [50, 70] },
    left_arm: { d: 'M16.5 39 H22 L25.5 42.5 V100 L22 104 H16.5 L13 100 V42.5 Z', at: [19, 72] },
    right_arm: { d: 'M78 39 H83.5 L87 42.5 V100 L83.5 104 H78 L74.5 100 V42.5 Z', at: [81, 72] },
    left_leg: { d: 'M36.5 104 H45.5 L48.5 107 V188 L45 196 H37 L33.5 188 V107 Z', at: [41, 150] },
    right_leg: { d: 'M54.5 104 H63.5 L66.5 107 V188 L63 196 H55 L51.5 188 V107 Z', at: [59, 150] },
  };
  /** Joint hairlines, as [x1, y1, x2, y2]: shoulders and elbows, the waist, the knees. */
  const JOINTS: readonly [number, number, number, number][] = [
    [13, 49, 25.5, 49],
    [74.5, 49, 87, 49],
    [13, 60, 25.5, 60],
    [74.5, 60, 87, 60],
    [30, 86, 70, 86],
    [33.5, 128, 48.5, 128],
    [51.5, 128, 66.5, 128],
  ];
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
      {#each BODY_PARTS as p (p)}
        {@const i = hurt(p)}
        <path class="cp-doll-part" data-part={p} data-tone={i?.look} data-gone={b.t === 'missing' || undefined} d={SHAPES[p].d} />
      {/each}
      {#if b.t !== 'missing'}
        {#each JOINTS as j, k (k)}<line class="cp-doll-joint" x1={j[0]} y1={j[1]} x2={j[2]} y2={j[3]} />{/each}
      {/if}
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
