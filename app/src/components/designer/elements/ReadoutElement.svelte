<script lang="ts">
  /**
   * `readout`: a number or word with its label, unit and icon; variants plain, boxed, row (the
   * look). In a small cell the tone word goes first, then the type shrinks, then the unit goes, then
   * the label takes two lines and the value shrinks under it, last the label goes
   * (lib/designer/fit.ts `readoutFit`): a value is never cut short. Before the label goes in a row
   * too short to have it above the value, it goes beside it ("FOOD 82%"). A label that went is
   * marked `data-unnamed` for the render check. The screen reader text always has every part.
   */
  import type { ReadoutEl, Tone } from '@/lib/designer/panel';
  import type { SignalDef } from '@/lib/designer/signals';
  import { TONE_WORD, isMissing, readingText, splitUnit, unitOf, type Reading } from '@/lib/designer/values';
  import { readoutFit, toneWordPx } from '@/lib/designer/fit';
  import { FACE_STACK } from '@/lib/designer/look';
  import { inUtc } from '@/lib/designer/zone';
  import MissingFace from './MissingFace.svelte';
  import FigureText from './FigureText.svelte';
  import PanelIcon from './PanelIcon.svelte';

  let {
    el,
    r,
    def,
    tone,
    wrong = false,
    now,
    labelPx = 14,
    valuePx = 18,
    variant = 'plain',
    rows = false,
    wide = 1,
  }: { el: ReadoutEl; r: Reading; def: SignalDef | undefined; tone: Tone | null; wrong?: boolean; now: number; labelPx?: number; valuePx?: number; variant?: string; /** A block of colour beside it (a palette's `rows`). */ rows?: boolean; wide?: number } = $props();
  const utc = inUtc();
  const missing = $derived(wrong || isMissing(r));
  // A metre signal picks its unit by size; an element that names its own unit keeps whole numbers.
  const format = $derived(el.format ?? (el.unit && def?.kind.t === 'number' && def.kind.unit === 'm' ? 'int' : undefined));
  const unit = $derived(el.unit ?? unitOf(def, format));
  const text = $derived(wrong || isMissing(r) ? '' : readingText(r, def, { format, map: el.map, now, utc }));
  /** The figure and its unit apart (a unit the format wrote, "81%", is drawn as small as an own one). */
  const split = $derived(splitUnit(text, unit));
  const word = $derived(tone && tone !== 'dim' ? TONE_WORD[tone] : '');
  /** Drawn beside the value: not "OK", which the value's own word already says ("All on"); screen readers get it. */
  const drawn = $derived(tone === 'ok' ? '' : word);
  let w = $state(0);
  let h = $state(0);
  // The variant's own frame takes room: boxed a border and padding, row its left bar.
  const inset = $derived(variant === 'boxed' ? 16 : variant === 'row' ? 18 : rows ? 10 : 0);
  const at = (width: number, beside = false, row = variant === 'row') =>
    readoutFit({ w: w - inset, h: h - (variant === 'boxed' ? 6 : 0), label: (el.label ?? '') + (el.icon ? '  ' : ''), value: missing ? '–' : split.figure, unit: missing ? '' : split.unit, toneWord: drawn, labelPx, valuePx, row: beside || row, beside, wide: width });
  const rowFit = $derived(at(wide));
  /** The row's name beside its value; where that would cost the name, it goes above, as in every other look. */
  const asRow = $derived(variant === 'row' && (!(el.label || el.icon) || !h || !!rowFit.label));
  const own = $derived(asRow ? rowFit : at(wide, false, false));
  /** A long word in a small cell: a wide face would take it under 11 px, so it is set in the plain one. */
  const plain = $derived(wide > 1 && own.valuePx < 11);
  const above = $derived(plain ? at(1, false, asRow) : own);
  /**
   * A low, wide row (a label above the value would be smaller than the look's): the label beside
   * it. By the cell alone, so a value that is missing sits as one that is there.
   */
  const side = $derived(!!(el.label || el.icon) && !asRow && h > 0 && h * 0.3 < labelPx && w >= 3 * h ? at(plain ? 1 : wide, true) : null);
  const beside = $derived(!!side?.label);
  const fit = $derived(beside && side ? side : above);
</script>

<div class="cp-readout" data-align={el.align ?? 'start'} data-tone={tone ?? undefined} data-beside={beside ? '' : undefined} data-row={asRow || undefined} data-unnamed={el.label && !fit.label ? el.label : undefined} style:--cp-beside-px={beside ? `${fit.labelPx}px` : undefined} bind:clientWidth={w} bind:clientHeight={h}>
  {#if (el.label || el.icon) && fit.label}
    <span class="cp-label" style:font-size="{fit.labelPx}px" style:white-space={fit.lines === 2 ? 'normal' : undefined} aria-hidden={missing ? undefined : 'true'}>{#if el.icon}<PanelIcon name={el.icon} class="cp-icon" />{/if}{el.label ?? ''}</span>
  {/if}
  {#if missing}
    <MissingFace r={isMissing(r) ? r : { t: 'bad' }} {wrong} />
  {:else}
    <span class="cp-readout-line" aria-hidden="true">
      <span class="cp-value" style:font-size="{fit.valuePx}px" style:font-family={plain ? FACE_STACK.inter : undefined}><FigureText {text} {unit} showUnit={fit.unit} /></span>
      {#if drawn && fit.tone}<span class="cp-tone-word" style:font-size="{toneWordPx(fit.labelPx)}px">{drawn}</span>{/if}
    </span>
    <span class="cp-sr">{el.label ? `${el.label}: ` : ''}{text}{unit ? ` ${unit}` : ''}{word ? `, ${word}` : ''}</span>
  {/if}
</div>
