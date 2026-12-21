<script lang="ts">
  /**
   * When a blueprint or a mission was added to the game (spec first-seen-version): `Added in 5.0`,
   * or a muted `4.10 or earlier` for what was already in the oldest build known (only with
   * `baseline`; lists leave those out, so the new ones stand out). The details (first build, first
   * LIVE build, PTU only, removed, source) are the tooltip; the detail views show them as text, so
   * the accessible name stays short (a row button reads its chip once, not every detail). A dashed
   * outline marks PTU only, never colour alone. `compact` (list rows and tiles, where the chip sits
   * beside a truncating line): the label only, PTU only as the dashed outline and removed as a
   * struck-through label, each also said to screen readers. Same height as the other badges: no
   * layout shift.
   */
  import Sparkles from '@lucide/svelte/icons/sparkles';
  import type { AddedIn } from '@/lib/contract/types';
  import { addedHint, addedLabel } from '@/lib/addedin';
  import { cn } from '@/lib/utils';

  let {
    added,
    baseline = false,
    compact = false,
    class: className = '',
  }: { added: AddedIn | null | undefined; baseline?: boolean; compact?: boolean; class?: string } = $props();
  const show = $derived(!!added && (baseline || !added.at_or_before));
</script>

{#if show && added}
  {@const hint = addedHint(added)}
  <span
    class={cn(
      'inline-flex h-5 shrink-0 items-center gap-1 rounded-full border px-2 text-[11px] font-medium whitespace-nowrap',
      added.at_or_before ? 'border-border text-muted-foreground font-normal' : 'border-primary/45 bg-primary/10 text-primary',
      added.ptu_only && 'border-dashed',
      className,
    )}
    title={hint}
    data-hint={hint}
  >
    {#if !added.at_or_before}<Sparkles class="size-3" aria-hidden="true" />{/if}
    {#if compact}
      <span class={cn(added.removed && 'line-through decoration-1')}>{addedLabel(added)}</span>{#if added.ptu_only}<span class="sr-only">, PTU only so far</span>{/if}{#if added.removed}<span class="sr-only">, removed since</span>{/if}
    {:else}
      {addedLabel(added)}{#if added.ptu_only}<span class="font-normal">&nbsp;· PTU</span>{/if}{#if added.removed}<span class="font-normal">&nbsp;· removed</span>{/if}
    {/if}
  </span>
{/if}
