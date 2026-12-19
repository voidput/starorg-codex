<script lang="ts">
  /** Settings: the rest of an explanation, opened by a DetailsToggle with `controls` = this `id`. */
  import type { Snippet } from 'svelte';
  import { cn } from '@/lib/utils';

  let { id, open, class: className = '', children }: { id: string; open: boolean; class?: string; children: Snippet } = $props();
</script>

<div {id} hidden={!open} class={cn('border-primary/40 bg-background/50 text-muted-foreground grid gap-1.5 rounded-r-md border-l-2 px-3 py-2 text-xs leading-relaxed', className)}>
  {@render children()}
</div>
