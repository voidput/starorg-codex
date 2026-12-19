<script lang="ts">
  /**
   * The one empty state: muted, centred. Inside a table pass `colspan` and it becomes a full-width row.
   * `action` (optional) is a way out under the text, e.g. a "Clear filters" button.
   */
  import type { Snippet } from 'svelte';

  import { cn } from '@/lib/utils';

  let { colspan, class: className, children, action }: { colspan?: number; class?: string; children: Snippet; action?: Snippet } = $props();
</script>

{#if colspan}
  <tr>
    <td {colspan} class={cn('text-muted-foreground py-6 text-center text-sm', className)}>
      {@render children()}
      {#if action}<div class="mt-2 flex flex-wrap justify-center gap-2">{@render action()}</div>{/if}
    </td>
  </tr>
{:else if action}
  <div class={cn('text-muted-foreground grid justify-items-center gap-2 py-6 text-center text-sm', className)}>
    <p class="m-0">{@render children()}</p>
    <div class="flex flex-wrap justify-center gap-2">{@render action()}</div>
  </div>
{:else}
  <p class={cn('text-muted-foreground m-0 py-6 text-center text-sm', className)}>{@render children()}</p>
{/if}
