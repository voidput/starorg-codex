<script lang="ts">
  /**
   * The primary Apply action (spec 9.1: one of the three chamfer + glow places). The focus ring is
   * drawn inside (a dark line 2px in from the edge): the chamfer clip-path would cut an outer ring away.
   */
  import Rocket from '@lucide/svelte/icons/rocket';
  import LoaderCircle from '@lucide/svelte/icons/loader-circle';
  import { cn } from '@/lib/utils';

  let {
    label,
    busy = false,
    disabled = false,
    onclick,
    describedby = undefined,
    title = undefined,
    class: className = '',
  }: { label: string; busy?: boolean; disabled?: boolean; onclick: () => void; describedby?: string; title?: string; class?: string } = $props();
</script>

<button
  type="button"
  class={cn(
    'bg-primary text-primary-foreground chamfer-sm shadow-glow-sm hover:shadow-glow-md inline-flex h-9 items-center gap-2 px-4 text-[13px] font-semibold outline-none transition-shadow focus-visible:shadow-[inset_0_0_0_2px_var(--primary),inset_0_0_0_4px_var(--primary-foreground)] disabled:pointer-events-none disabled:opacity-50',
    className,
  )}
  disabled={disabled || busy}
  aria-busy={busy}
  aria-describedby={describedby}
  {title}
  {onclick}
>
  {#if busy}<LoaderCircle class="size-4 animate-spin" aria-hidden="true" />{:else}<Rocket class="size-4" aria-hidden="true" />{/if}
  {label}
</button>
