<script lang="ts">
  /** `readout`: a number or word with its label, unit and icon; variants plain, boxed, row (the look). */
  import type { ReadoutEl, Tone } from '@/lib/designer/panel';
  import type { SignalDef } from '@/lib/designer/signals';
  import { TONE_WORD, isMissing, readingText, unitOf, type Reading } from '@/lib/designer/values';
  import MissingFace from './MissingFace.svelte';
  import PanelIcon from './PanelIcon.svelte';

  let { el, r, def, tone, wrong = false, now }: { el: ReadoutEl; r: Reading; def: SignalDef | undefined; tone: Tone | null; wrong?: boolean; now: number } = $props();
  const unit = $derived(el.unit ?? unitOf(def, el.format));
</script>

<div class="cp-readout" data-align={el.align ?? 'start'} data-tone={tone ?? undefined}>
  {#if el.label || el.icon}
    <span class="cp-label">{#if el.icon}<PanelIcon name={el.icon} class="cp-icon" />{/if}{el.label ?? ''}</span>
  {/if}
  {#if wrong || isMissing(r)}
    <MissingFace r={isMissing(r) ? r : { t: 'bad' }} {wrong} />
  {:else}
    <span class="cp-value">{readingText(r, def, { format: el.format, map: el.map, now })}{#if unit}<span class="cp-unit">{unit}</span>{/if}</span>
    {#if tone && tone !== 'dim'}<span class="cp-tone-word">{TONE_WORD[tone]}</span>{/if}
  {/if}
</div>
