<script lang="ts">
  /**
   * Whether a blueprint is owned, shown one way everywhere. `mark` (rows, tiles): a green tick or
   * an empty ring, words for screen readers; `badge` (headers): a square badge with the word.
   * Maybe owned is the same in both: a dashed square badge with a dashed ring and the word
   * "Maybe" (an owned name could be this blueprint; it counts as not owned).
   */
  import CircleCheck from '@lucide/svelte/icons/circle-check';
  import Circle from '@lucide/svelte/icons/circle';
  import CircleDashed from '@lucide/svelte/icons/circle-dashed';
  import type { OwnState } from '@/lib/bpviews';
  import { cn } from '@/lib/utils';

  let { state, variant = 'mark', hint = undefined, class: className = '' }: { state: OwnState; variant?: 'mark' | 'badge'; hint?: string; class?: string } = $props();
  const MAYBE_HINT = 'Maybe owned: an owned name could be this blueprint or another one. Counts as not owned.';
</script>

{#if state === 'maybe'}
  <span class={cn('border-foreground/45 text-foreground/85 inline-flex h-5 shrink-0 items-center gap-1 rounded-[5px] border border-dashed px-1.5 text-[11px] font-semibold whitespace-nowrap', className)} title={hint ?? MAYBE_HINT}>
    <CircleDashed class="size-3" aria-hidden="true" />Maybe
  </span>
{:else if variant === 'badge'}
  <span class={cn('inline-flex h-5 shrink-0 items-center gap-1 rounded-[5px] border px-1.5 text-[11px] font-semibold whitespace-nowrap', state === 'owned' ? 'border-success/45 text-success' : 'border-border text-muted-foreground', className)} title={hint}>
    {#if state === 'owned'}<CircleCheck class="size-3" aria-hidden="true" />Owned{:else}<Circle class="size-3" aria-hidden="true" />Not owned{/if}
  </span>
{:else if state === 'owned'}
  <span class={cn('text-success inline-flex shrink-0', className)} title={hint ?? 'Owned'}><CircleCheck class="size-4" aria-hidden="true" /><span class="sr-only">Owned</span></span>
{:else}
  <span class={cn('text-muted-foreground/70 inline-flex shrink-0', className)} title={hint ?? 'Not owned'}><Circle class="size-4" aria-hidden="true" /><span class="sr-only">Not owned</span></span>
{/if}
