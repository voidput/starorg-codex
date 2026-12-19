<script lang="ts">
  /** A record's state in Diff: ADDED / REMOVED / CHANGED in green, red, amber. Used only by Diff. */
  import type { RecordState } from '@/lib/contract/dev';
  import { cn } from '@/lib/utils';

  let { state, class: className }: { state: RecordState; class?: string } = $props();
</script>

<span
  class={cn(
    'inline-block w-[66px] shrink-0 rounded px-1 py-[3px] text-center text-[10px] leading-none font-bold tracking-[0.04em] uppercase',
    state === 'added' ? 'bg-success/15 text-success' : state === 'removed' ? 'bg-destructive/15 text-destructive' : 'bg-warning/15 text-warning',
    className,
  )}>{state}</span
>
