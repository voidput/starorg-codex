<script lang="ts">
  /** Text with the search words marked (`highlightParts`). */
  import { highlightParts } from '@/lib/shops';

  let { text, query }: { text: string; query: string } = $props();
  const parts = $derived(highlightParts(text, query));
</script>

{#each parts as p, i (i)}{#if p.hit}<mark class="bg-primary/30 text-foreground rounded-[2px]">{p.text}</mark>{:else}{p.text}{/if}{/each}
