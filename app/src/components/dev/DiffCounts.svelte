<script lang="ts">
  /**
   * +added / −removed / ~changed counts of a Diff tree node, in fixed slots so they line up down
   * the tree; a zero keeps its slot but is not drawn. Used only by Diff.
   */
  import type { DiffCounts } from '@/lib/contract/dev';
  import { int } from '@/lib/format';
  import { cn } from '@/lib/utils';

  let { counts }: { counts: DiffCounts } = $props();
  const cell = 'mono min-w-[34px] rounded px-1 py-px text-center text-[11px] font-semibold';
</script>

<span class="ml-auto flex shrink-0 items-center gap-1" aria-hidden="true">
  <span class={cn(cell, 'bg-success/12 text-success', !counts.added && 'invisible')}>+{int(counts.added)}</span>
  <span class={cn(cell, 'bg-destructive/12 text-destructive', !counts.removed && 'invisible')}>−{int(counts.removed)}</span>
  <span class={cn(cell, 'bg-warning/12 text-warning', !counts.changed && 'invisible')}>~{int(counts.changed)}</span>
</span>
