<script lang="ts">
  /**
   * "Parts of this page": the keyboard's and screen reader's way to pick what a comment is about.
   * One tab stop; arrows, Home and End move, and the part is outlined in the drawing; Enter or
   * Space opens the comment box.
   */
  import ChevronRight from '@lucide/svelte/icons/chevron-right';
  import type { Spot } from '@/lib/designer/draftSpots';
  import { cn } from '@/lib/utils';

  let { spots, onlook, onpick, title }: { spots: readonly Spot[]; /** The one with the focus; null: none. */ onlook: (s: Spot | null) => void; onpick: (s: Spot) => void; title: string } = $props();

  const uid = $props.id();
  let open = $state(false);
  let at = $state(0);
  let list = $state<HTMLUListElement | null>(null);
  const now = $derived(Math.min(at, spots.length - 1));

  function go(i: number) {
    at = Math.max(0, Math.min(spots.length - 1, i));
    list?.querySelectorAll<HTMLElement>('[role="option"]')[at]?.focus();
  }
  function keys(e: KeyboardEvent, s: Spot) {
    if (e.key === 'ArrowDown') go(now + 1);
    else if (e.key === 'ArrowUp') go(now - 1);
    else if (e.key === 'Home') go(0);
    else if (e.key === 'End') go(spots.length - 1);
    else if (e.key === 'Enter' || e.key === ' ') onpick(s);
    else return;
    e.preventDefault();
  }
</script>

{#if spots.length}
  <div class="grid min-w-0 gap-1">
    <button type="button" class="focus-visible:ring-ring/60 flex w-fit items-center gap-1.5 rounded-md text-[13px] font-medium outline-none focus-visible:ring-2 pointer-coarse:min-h-11" aria-expanded={open} aria-controls="{uid}-l" onclick={() => (open = !open)}>
      <ChevronRight class={cn('size-4 shrink-0 transition-transform motion-reduce:transition-none', open && 'rotate-90')} aria-hidden="true" /> {title} ({spots.length})
    </button>
    <ul bind:this={list} id="{uid}-l" role="listbox" aria-label={title} hidden={!open} class="dz-box max-h-56 min-w-0 overflow-y-auto p-1 text-[13px]" onfocusout={() => onlook(null)}>
      {#each spots as s, i (s.key)}
        <li role="option" aria-selected={i === now} tabindex={i === now ? 0 : -1} class={cn('hover:bg-accent focus-visible:ring-ring/60 flex min-h-7 cursor-default items-center rounded px-2 py-1 outline-none focus-visible:ring-2 focus-visible:ring-inset pointer-coarse:min-h-11', s.part && 'pl-6', i === now && 'bg-accent/60')} onfocus={() => ((at = i), onlook(s))} onkeydown={(e) => keys(e, s)} onclick={() => onpick(s)}><span class="min-w-0 [overflow-wrap:anywhere]">{s.part ? s.part.name : s.label}</span></li>
      {/each}
    </ul>
  </div>
{/if}
