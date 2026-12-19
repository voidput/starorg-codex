<script lang="ts">
  /** Text with the search's words marked (Blueprints page: names, makers, missions, factions, systems). */
  import { highlight } from '@/lib/bpviews';

  let { text, q = '' }: { text: string; q?: string } = $props();
  const parts = $derived(q.trim() ? highlight(text, q) : null);
</script>

{#if parts}{#each parts as p, i (i)}{#if p.hit}<mark class="bg-primary/30 text-foreground rounded-[2px]">{p.t}</mark>{:else}{p.t}{/if}{/each}{:else}{text}{/if}
