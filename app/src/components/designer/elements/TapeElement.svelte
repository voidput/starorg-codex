<script lang="ts">
  /** `tape`: a scale that moves under a fixed mark (`step` between ticks, `span` shown); variants ticks (across) and ladder (up and down). */
  import type { TapeEl } from '@/lib/designer/panel';
  import type { SignalDef } from '@/lib/designer/signals';
  import { isMissing, readingText, type Reading } from '@/lib/designer/values';
  import MissingFace from './MissingFace.svelte';

  let { el, r, def, wrong = false, variant }: { el: TapeEl; r: Reading; def: SignalDef | undefined; wrong?: boolean; variant: string } = $props();
  const unit = $derived(def && def.kind.t === 'number' ? def.kind.unit : '');
  const span = $derived(el.span ?? (unit === 'deg' ? 90 : unit === 'm' ? 1000 : 200));
  const step = $derived(el.step ?? span / 8);
  const v = $derived(r.t === 'number' && !wrong ? r.v : null);
  /** Ticks in view: their value and place 0..100 along the tape. */
  const ticks = $derived.by(() => {
    if (v === null || !(step > 0)) return [];
    const lo = v - span / 2;
    const first = Math.ceil(lo / step) * step;
    const out: { at: number; label: string; labelled?: boolean }[] = [];
    for (let t = first, i = 0; t <= v + span / 2 && i < 64; t += step, i++) {
      const shown = unit === 'deg' ? ((Math.round(t) % 360) + 360) % 360 : Math.round(t);
      out.push({ at: ((t - lo) / span) * 100, label: String(shown) });
    }
    // At most about six labels, none under the value at the mark.
    const every = Math.max(1, Math.ceil(out.length / 6));
    return out.map((t, i) => ({ ...t, labelled: i % every === 0 && Math.abs(t.at - 50) > 12 }));
  });
  const ladder = $derived(variant === 'ladder');
</script>

<div class="cp-tape" data-ladder={ladder || undefined}>
  {#if wrong || isMissing(r) || v === null}
    <MissingFace r={isMissing(r) ? r : { t: 'bad' }} wrong={wrong || !isMissing(r)} />
  {:else}
    <svg viewBox="0 0 100 100" preserveAspectRatio="none" aria-hidden="true">
      {#each ticks as t (t.label + t.at)}
        {#if ladder}
          <line class="cp-tick" x1="70" x2="100" y1={100 - t.at} y2={100 - t.at} vector-effect="non-scaling-stroke" />
        {:else}
          <line class="cp-tick" x1={t.at} x2={t.at} y1="60" y2="100" vector-effect="non-scaling-stroke" />
        {/if}
      {/each}
      {#if ladder}
        <line class="cp-mark" x1="0" x2="100" y1="50" y2="50" vector-effect="non-scaling-stroke" />
      {:else}
        <line class="cp-mark" x1="50" x2="50" y1="0" y2="100" vector-effect="non-scaling-stroke" />
      {/if}
    </svg>
    <span class="cp-tape-labels" aria-hidden="true">
      {#each ticks.filter((t) => t.labelled) as t (t.label + t.at)}
        <span class="cp-tape-label" style={ladder ? `top: ${100 - t.at}%` : `left: ${t.at}%`}>{t.label}</span>
      {/each}
    </span>
    <span class="cp-value cp-tape-value">{readingText(r, def)}</span>
  {/if}
</div>
