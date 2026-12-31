<script lang="ts">
  /**
   * `steps`: phases with the current one lit, the first whose rule holds. With `trail` those before
   * it are filled as done (a sequence); without, they are equals (modes). In a row, under each other,
   * or as pips with the current one in words when the cell is small. The lit plate is one of its
   * own that slides from step to step (instruments.css `.cp-step-lit`); the trail fills behind it.
   */
  import type { StepsEl } from '@/lib/designer/panel';
  import type { RuleValues } from '@/lib/designer/rules';
  import type { TelemetrySignals } from '@/lib/contract/telemetry';
  import { stateIndex, unreadable } from '@/lib/designer/keyState';
  import { stepsLayout } from '@/lib/designer/instruments';
  import { MISSING_WORD } from '@/lib/designer/values';
  import MissingFace from './MissingFace.svelte';

  let { el, values, rule, labelPx = 14, wide = 1 }: { el: StepsEl; values: TelemetrySignals | null; rule: RuleValues; labelPx?: number; wide?: number } = $props();
  let w = $state(0);
  let h = $state(0);
  const at = $derived(stateIndex(el.steps, rule));
  const lost = $derived(at < 0 ? unreadable(el.steps.map((s) => s.when), values) : null);
  const head = $derived(el.label && h >= 64 ? Math.min(labelPx, h * 0.2) : 0);
  const lay = $derived(stepsLayout({ w, h: h - head * 1.4, n: el.steps.length, longest: Math.max(...el.steps.map((s) => s.label.length)), px: labelPx, wide }));
  const cur = $derived(at >= 0 ? el.steps[at]! : null);
</script>

<div class="cp-steps" data-dir={lay.dir} bind:clientWidth={w} bind:clientHeight={h}>
  {#if head}<span class="cp-label" style:font-size="{head}px" aria-hidden="true">{el.label}</span>{/if}
  <ol aria-label={el.label ?? 'Phases'} style:--n={el.steps.length} style:--at={Math.max(0, at)} style:font-size="{lay.px}px">
    <li class="cp-step-lit" aria-hidden="true" data-off={at < 0 || undefined} data-tone={cur?.tone ?? undefined}></li>
    {#each el.steps as s, i (i)}
      <li style:--i={i + 1} data-now={i === at || undefined} data-done={(el.trail && at > i) || undefined} data-tone={i === at ? (s.tone ?? undefined) : undefined} aria-current={i === at ? 'step' : undefined}>
        <span class={lay.dir === 'pips' ? 'cp-sr' : 'cp-step-word'}>{s.label}</span>
      </li>
    {/each}
  </ol>
  {#if lay.dir === 'pips'}
    <span class="cp-steps-now" aria-hidden="true" style:font-size="{lay.px}px">{#if lost}<MissingFace r={lost} compact />{:else}{cur?.label ?? '\u2013'}{/if}</span>
  {:else if lost}
    <span class="cp-steps-lost">{MISSING_WORD[lost.t]}</span>
  {/if}
</div>
