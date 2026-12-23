<script lang="ts">
  /**
   * The standby's link diagram (lib/linkDiagram.ts has the table): the PC app and the game as
   * two dots, filled when that end is there, and the line between them solid (up), dashed
   * (being made) or broken (not there). Decorative: hidden from assistive tech, the sentence
   * beside it says the same. Quiet: muted colours, the line green only while it is up; nothing
   * moves. `compact`: the one-line size for a banner.
   */
  import type { LinkDiagramView } from '@/lib/linkDiagram';
  import { cn } from '@/lib/utils';

  let { view, compact = false, class: className = '' }: { view: LinkDiagramView; compact?: boolean; class?: string } = $props();
</script>

{#snippet node(label: string, on: boolean)}
  <span class="inline-flex items-center gap-1.5">
    <span class={cn('ld-dot shrink-0 rounded-full border-2', compact ? 'size-2.5' : 'size-3', on ? 'bg-foreground/70 border-0' : 'border-muted-foreground bg-transparent')}></span>
    <span class="text-muted-foreground text-[11.5px] font-semibold tracking-wider uppercase">{label}</span>
  </span>
{/snippet}

<span class={cn('ld inline-flex items-center', compact ? 'gap-2' : 'gap-2.5', className)} aria-hidden="true" data-link-diagram={`${view.app}-${view.line}-${view.game}`}>
  {@render node('PC app', view.app === 'filled')}
  {#if view.line === 'broken'}
    <span class={cn('inline-flex items-center justify-between', compact ? 'w-10' : 'w-14')}>
      <span class="bg-muted-foreground/70 h-0.5 w-[32%] rounded-full"></span>
      <span class="bg-muted-foreground/70 h-0.5 w-[32%] rounded-full"></span>
    </span>
  {:else}
    <span class={cn('ld-line h-0 border-t-2', compact ? 'w-10' : 'w-14', view.line === 'solid' ? 'border-success/80 border-solid' : 'border-muted-foreground/70 border-dashed')}></span>
  {/if}
  {@render node('Game', view.game === 'filled')}
</span>
