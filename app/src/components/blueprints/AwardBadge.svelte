<script module lang="ts">
  import type { AwardTone } from '@/lib/bpviews';
  /** The tone's colour (CSS variable): Guaranteed has its own token, never the owned green. */
  export const TONE_VAR: Record<AwardTone, string> = {
    guaranteed: 'var(--guaranteed)',
    pool: 'var(--info)',
    chance: 'var(--warning)',
    none: 'var(--muted-foreground)',
    unknown: 'var(--muted-foreground)',
  };
</script>

<script lang="ts">
  /**
   * How sure a mission is to award a blueprint, as a round badge (ownership badges are square, so
   * the two never read alike): Guaranteed, Pool · 1 of N, Chance · N%, No known mission, Not known.
   * Icon + text, never colour alone. The same badge in every view and in the legend.
   */
  import Check from '@lucide/svelte/icons/check';
  import CircleDot from '@lucide/svelte/icons/circle-dot';
  import Percent from '@lucide/svelte/icons/percent';
  import CircleDashed from '@lucide/svelte/icons/circle-dashed';
  import { cn } from '@/lib/utils';

  let { tone, label, hint = undefined, class: className = '' }: { tone: AwardTone; label: string; hint?: string; class?: string } = $props();
  const CLS: Record<AwardTone, string> = {
    guaranteed: 'border-guaranteed/45 bg-guaranteed/10 text-guaranteed',
    pool: 'border-info/45 bg-info/10 text-info',
    chance: 'border-warning/45 bg-warning/10 text-warning',
    none: 'border-border text-muted-foreground font-normal',
    unknown: 'border-dashed border-border text-muted-foreground font-normal',
  };
</script>

<span class={cn('inline-flex h-5 shrink-0 items-center gap-1 rounded-full border px-2 text-[11px] font-semibold whitespace-nowrap', CLS[tone], className)} title={hint}>
  {#if tone === 'guaranteed'}<Check class="size-3" strokeWidth={3} aria-hidden="true" />{:else if tone === 'pool'}<CircleDot class="size-3" aria-hidden="true" />{:else if tone === 'chance'}<Percent class="size-3" aria-hidden="true" />{:else if tone === 'unknown'}<CircleDashed class="size-3" aria-hidden="true" />{/if}
  {label}
</span>
