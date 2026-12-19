<script lang="ts">
  /** Settings: the "Details" link that opens a DetailsPanel (same look as SwitchRow's details). */
  import ChevronDown from '@lucide/svelte/icons/chevron-down';
  import { cn } from '@/lib/utils';

  let { controls, label = 'Details', open = $bindable(false), class: className = '' }: { controls: string; label?: string; open?: boolean; class?: string } = $props();
</script>

<button
  type="button"
  class={cn('text-primary focus-visible:ring-ring/60 inline-flex w-fit items-center gap-0.5 rounded-sm text-xs whitespace-nowrap outline-none hover:underline focus-visible:ring-2', className)}
  aria-expanded={open}
  aria-controls={controls}
  onclick={() => (open = !open)}>{label}<ChevronDown class={cn('size-3 transition-transform', open && 'rotate-180')} aria-hidden="true" /></button
>
