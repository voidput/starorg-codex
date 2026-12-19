<script lang="ts">
  /**
   * Table · Collection · Plan: a radio group (arrow keys move and pick, one tab stop), visibly
   * apart from the All / Owned / Not owned mode. The words hide before the search shrinks (the
   * top bar is a size container); each option keeps its name and a tooltip. Picking a view
   * makes it the default; a view reached through a link ("Open in Plan") offers "Make default".
   */
  import Table from '@lucide/svelte/icons/table';
  import LayoutGrid from '@lucide/svelte/icons/layout-grid';
  import Columns2 from '@lucide/svelte/icons/columns-2';
  import { VIEWS, type BpView } from '@/lib/bpviews';
  import { cn } from '@/lib/utils';

  let { value, saved, onpick, onremember }: { value: BpView; saved: BpView; onpick: (v: BpView) => void; onremember: () => void } = $props();
  const ICON = { table: Table, collection: LayoutGrid, plan: Columns2 } as const;
  let root = $state<HTMLElement | null>(null);

  function onkeydown(e: KeyboardEvent) {
    const step = e.key === 'ArrowRight' || e.key === 'ArrowDown' ? 1 : e.key === 'ArrowLeft' || e.key === 'ArrowUp' ? -1 : 0;
    const to = e.key === 'Home' ? 0 : e.key === 'End' ? VIEWS.length - 1 : step ? (VIEWS.findIndex((v) => v.id === value) + step + VIEWS.length) % VIEWS.length : -1;
    if (to < 0) return;
    e.preventDefault();
    onpick(VIEWS[to]!.id);
    root?.querySelectorAll<HTMLElement>('[role="radio"]')[to]?.focus();
  }
</script>

<div class="border-border flex shrink-0 items-center gap-2.5 border-l pl-3">
  <div class="hidden flex-col text-right leading-tight @min-[110rem]:flex">
    <span id="bp-view-label" class="text-muted-foreground font-mono text-[10.5px] font-semibold tracking-[0.14em] uppercase">View</span>
    {#if value === saved}
      <span class="text-muted-foreground text-[11px] whitespace-nowrap">your default</span>
    {:else}
      <button type="button" class="text-primary text-[11px] whitespace-nowrap underline underline-offset-2" onclick={onremember}>Make default</button>
    {/if}
  </div>
  <!-- svelte-ignore a11y_interactive_supports_focus -->
  <div bind:this={root} role="radiogroup" aria-label="View" class="flex gap-1" {onkeydown}>
    {#each VIEWS as v (v.id)}
      {@const Icon = ICON[v.id]}
      {@const on = v.id === value}
      <button
        type="button"
        role="radio"
        aria-checked={on}
        aria-label={v.label}
        title={v.hint}
        tabindex={on ? 0 : -1}
        class={cn(
          'focus-visible:ring-ring/60 flex h-9 items-center gap-1.5 rounded-lg border px-2.5 text-[12.5px] font-semibold whitespace-nowrap transition-colors outline-none focus-visible:ring-2',
          on ? 'border-primary bg-primary/12 text-primary shadow-[inset_0_-2px_0_var(--primary)]' : 'border-border text-foreground/80 hover:border-input hover:bg-accent/40 hover:text-foreground',
        )}
        onclick={() => onpick(v.id)}
      >
        <Icon class="size-4" aria-hidden="true" />
        <span class="hidden @min-[94rem]:inline" aria-hidden="true">{v.label}</span>
      </button>
    {/each}
  </div>
  {#if value !== saved}
    <button type="button" class="text-primary text-[11px] whitespace-nowrap underline underline-offset-2 @min-[110rem]:hidden" onclick={onremember}>Make default</button>
  {/if}
</div>
