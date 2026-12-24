<script lang="ts" generics="V extends string">
  /**
   * A few choices as buttons of full touch size (44 px), one pressed: a radio group the keyboard
   * reaches with Tab and moves through with the arrow keys. Used by the Devices screen where the
   * app's Segmented control is too small to tap.
   */
  import { cn } from '@/lib/utils';

  let { options, value, ariaLabel, onchange }: { options: { id: V; label: string }[]; value: V; ariaLabel: string; onchange: (v: V) => void } = $props();
  let root = $state<HTMLElement | null>(null);

  function key(e: KeyboardEvent, i: number) {
    const by = e.key === 'ArrowRight' || e.key === 'ArrowDown' ? 1 : e.key === 'ArrowLeft' || e.key === 'ArrowUp' ? -1 : 0;
    if (!by) return;
    e.preventDefault();
    const next = options[(i + by + options.length) % options.length]!;
    onchange(next.id);
    root?.querySelectorAll<HTMLButtonElement>('[role="radio"]')[options.indexOf(next)]?.focus();
  }
</script>

<div bind:this={root} role="radiogroup" aria-label={ariaLabel} class="flex flex-wrap gap-1">
  {#each options as o, i (o.id)}
    <button
      type="button"
      role="radio"
      aria-checked={o.id === value}
      tabindex={o.id === value ? 0 : -1}
      class={cn(
        'focus-visible:ring-ring/60 min-h-11 rounded-md border px-3 text-[13px] outline-none focus-visible:ring-2',
        o.id === value ? 'bg-primary text-primary-foreground border-primary' : 'hover:bg-accent/60',
      )}
      onclick={() => onchange(o.id)}
      onkeydown={(e) => key(e, i)}
    >
      {o.label}
    </button>
  {/each}
</div>
