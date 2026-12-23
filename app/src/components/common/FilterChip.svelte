<script lang="ts">
  /**
   * One filter chip (a toggle button): a label and an optional count. Pressed chips are
   * outlined in the accent colour. Used by the chip rows of Shops and Commodities. With
   * `mark` (on/off switches, the Loot screen's sources) a pressed chip shows a check and an
   * off one a dashed outline and struck label, so the two never look alike.
   */
  import Check from '@lucide/svelte/icons/check';
  import { cn } from '@/lib/utils';

  let {
    pressed,
    label,
    count,
    title,
    mark = false,
    class: className,
    onclick,
  }: { pressed: boolean; label: string; count?: number | null; title?: string; mark?: boolean; class?: string; onclick: () => void } = $props();
</script>

<button
  type="button"
  aria-pressed={pressed}
  {title}
  class={cn(
    'focus-visible:ring-ring/60 inline-flex h-6 items-center gap-1.5 rounded-full border px-2 text-[12px] outline-none focus-visible:ring-2',
    pressed ? 'border-primary bg-primary/15 text-foreground' : 'border-border hover:bg-muted text-muted-foreground hover:text-foreground',
    mark && !pressed && 'border-dashed',
    className,
  )}
  {onclick}
  >{#if mark && pressed}<Check class="size-3" aria-hidden="true" />{/if}<span class={cn(pressed && 'font-medium', mark && !pressed && 'line-through')}>{label}</span>{#if count !== undefined && count !== null}<span class="mono text-muted-foreground text-[11px]">{count}</span>{/if}</button
>
