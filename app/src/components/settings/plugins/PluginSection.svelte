<script lang="ts">
  /**
   * One section of a plugin's own settings (Settings > Add-ons > Plugins > a plugin): a heading
   * that opens and closes it, with a one-line summary while it is closed, so a page of settings
   * starts as a short list. Give `attention` to the one that needs something from the user: it
   * opens by itself and says "Needs attention" in words.
   *
   * The content stays in the page while closed (its ids can be found), and opens when search or
   * a link asks for something in it (`REVEAL_EVENT`, lib/settingsNav.svelte.ts).
   *
   * - `title`: the heading, two or three words ("Sign-in").
   * - `summary`: what is set now ("Signed in to relay.example.net"); shown while closed.
   * - `open`: open from the start; can be bound.
   * - `attention`: true opens it and marks it; going back to false leaves it as the user has it.
   * - `id`: an anchor other places link to.
   */
  import type { Snippet } from 'svelte';
  import ChevronRight from '@lucide/svelte/icons/chevron-right';
  import TriangleAlert from '@lucide/svelte/icons/triangle-alert';
  import { REVEAL_EVENT } from '@/lib/settingsNav.svelte';
  import { cn } from '@/lib/utils';

  let { title, summary = '', open = $bindable(false), attention = false, id = undefined, children }: { title: string; summary?: string; open?: boolean; attention?: boolean; id?: string; children: Snippet } = $props();

  const uid = $props.id();
  // Before the first paint, so it is never seen closed first.
  // svelte-ignore state_referenced_locally
  if (attention) open = true;
  // svelte-ignore state_referenced_locally
  let was = attention;
  $effect(() => {
    if (attention && !was) open = true;
    was = attention;
  });

  /** Something in it was asked for. The heading itself is not in it: it stays as it is. */
  function reveal(node: Element) {
    const on = () => (open = true);
    node.addEventListener(REVEAL_EVENT, on);
    return () => node.removeEventListener(REVEAL_EVENT, on);
  }
</script>

<section {id} class="scroll-mt-2 rounded-lg border" aria-labelledby="{uid}-t" data-plugin-section {@attach reveal}>
  <h3 class="m-0">
    <button
      type="button"
      class="hover:bg-accent/45 focus-visible:ring-ring/60 flex min-h-10 w-full items-center gap-2 rounded-lg px-3 py-2 text-left outline-none focus-visible:ring-2 pointer-coarse:min-h-11"
      aria-expanded={open}
      aria-controls="{uid}-c"
      aria-describedby={!open && summary ? `${uid}-s` : undefined}
      onclick={() => (open = !open)}
    >
      <ChevronRight class={cn('text-muted-foreground size-4 shrink-0 transition-transform motion-reduce:transition-none', open && 'rotate-90')} aria-hidden="true" />
      <span id="{uid}-t" class="shrink-0 text-[13px] font-medium">{title}</span>
      {#if attention}<span class="text-warning inline-flex shrink-0 items-center gap-1 text-[12px]"><TriangleAlert class="size-3.5" aria-hidden="true" /> Needs attention</span>{/if}
      {#if !open && summary}<span id="{uid}-s" class="text-muted-foreground min-w-0 flex-1 truncate text-right text-[12px]">{summary}</span>{/if}
    </button>
  </h3>
  <div id="{uid}-c" class="grid gap-3 px-3 pt-1 pb-3" hidden={!open}>{@render children()}</div>
</section>
