<script lang="ts">
  /** `timer`: the time left until a moment (a time signal) or a number of seconds; `done_text` once it is reached. */
  import type { TimerEl } from '@/lib/designer/panel';
  import type { SignalDef } from '@/lib/designer/signals';
  import { formatNumber, isMissing, type Reading } from '@/lib/designer/values';
  import MissingFace from './MissingFace.svelte';
  import TimerIcon from '@lucide/svelte/icons/timer';

  let { el, r, def, wrong = false, now }: { el: TimerEl; r: Reading; def: SignalDef | undefined; wrong?: boolean; now: number } = $props();
  const left = $derived(r.t !== 'number' || wrong ? null : def?.kind.t === 'time_ms' ? Math.round((r.v - now) / 1000) : Math.round(r.v));
  const done = $derived(left !== null && left <= 0);
</script>

<div class="cp-timer" data-done={done || undefined}>
  <span class="cp-label" style:--n={(el.label ?? '').length + 2}><TimerIcon class="cp-icon" aria-hidden="true" />{el.label ?? ''}</span>
  {#if wrong || isMissing(r) || left === null}
    <MissingFace r={isMissing(r) ? r : { t: 'bad' }} wrong={wrong || !isMissing(r)} />
  {:else if done}
    <span class="cp-value">{el.done_text ?? 'Done'}</span>
  {:else}
    <span class="cp-value">{formatNumber(left, undefined, 'duration')}</span>
  {/if}
</div>
