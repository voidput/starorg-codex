<script lang="ts">
  /** A plugin's state in a tree: a filled tick (on), an empty ring (off) or a warning sign (needs attention), each said in words too. */
  import CircleCheck from '@lucide/svelte/icons/circle-check';
  import Circle from '@lucide/svelte/icons/circle';
  import TriangleAlert from '@lucide/svelte/icons/triangle-alert';
  import type { PluginMark } from '@/lib/plugins';

  let { mark, words }: PluginMark = $props();
</script>

<span class="inline-flex shrink-0" title={words}>
  {#if mark === 'on'}<CircleCheck class="text-success size-3.5" aria-hidden="true" />
  {:else if mark === 'attention'}<TriangleAlert class="text-warning size-3.5" aria-hidden="true" />
  {:else}<Circle class="text-muted-foreground size-3.5" aria-hidden="true" />{/if}
  <span class="sr-only">({words})</span>
</span>
