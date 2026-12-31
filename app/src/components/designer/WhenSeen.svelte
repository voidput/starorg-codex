<script lang="ts">
  /**
   * A place of a fixed height whose content is made once it comes near the part of the page in view,
   * and stays: a list of some hundred drawn panels then answers a search or another order at once.
   */
  import type { Snippet } from 'svelte';

  let { class: className = '', children }: { class?: string; children: Snippet } = $props();
  let box = $state<HTMLElement | null>(null);
  let seen = $state(false);
  $effect(() => {
    if (!box || seen) return;
    // The scrolling column itself, or its edge would cut the margin off.
    const io = new IntersectionObserver((es) => (seen ||= es.some((e) => e.isIntersecting)), { root: box.closest('main'), rootMargin: '500px 0px' });
    io.observe(box);
    return () => io.disconnect();
  });
</script>

<div bind:this={box} class={className} inert>{#if seen}{@render children()}{/if}</div>
