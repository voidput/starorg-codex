<script lang="ts">
  /**
   * One filter chip (a toggle button): a label and an optional count. Pressed chips are
   * outlined in the accent colour. Used by the chip rows of Shops and Commodities.
   */
  import { cn } from '@/lib/utils';

  let {
    pressed,
    label,
    count,
    title,
    class: className,
    onclick,
  }: { pressed: boolean; label: string; count?: number | null; title?: string; class?: string; onclick: () => void } = $props();
</script>

<button
  type="button"
  aria-pressed={pressed}
  {title}
  class={cn(
    'focus-visible:ring-ring/60 inline-flex h-6 items-center gap-1.5 rounded-full border px-2 text-[12px] outline-none focus-visible:ring-2',
    pressed ? 'border-primary bg-primary/15 text-foreground' : 'border-border hover:bg-muted text-muted-foreground hover:text-foreground',
    className,
  )}
  {onclick}
  ><span class={cn(pressed && 'font-medium')}>{label}</span>{#if count !== undefined && count !== null}<span class="mono text-muted-foreground text-[11px]">{count}</span>{/if}</button
>
