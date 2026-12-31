<script lang="ts">
  /**
   * The paired page's pages side by side in one horizontal scroll-snap strip: a swipe moves
   * to the next page with the browser's own touch scrolling (no gesture code), and the tabs in
   * the bar jump there (instantly under reduced motion). The page shown follows the scroll
   * position; the others are `inert`, so Tab and screen readers stay on the shown one. Each page
   * scrolls vertically on its own when its content is taller than the window: by touch, wheel,
   * or keys once focused (the shown page is in the Tab order with a visible ring, as WebKitGTK
   * does not focus a scroller by itself). A page contains only its vertical overscroll: a
   * sideways drag on it must reach the strip, or a swipe would never change the page.
   */
  import type { Snippet } from 'svelte';
  import { keepDragsQuiet, setSwipedPage } from '@/lib/cockpit/swipePage';
  import { DISPLAY_PAGES, pageAt, type DisplayPage } from '@/lib/display';

  let { page, onpage, pages, order = DISPLAY_PAGES }: { page: DisplayPage; onpage: (p: DisplayPage) => void; pages: Record<DisplayPage, Snippet>; order?: readonly DisplayPage[] } = $props();

  setSwipedPage();
  let strip = $state<HTMLDivElement | null>(null);
  /** A tab asked for this page: scroll positions on the way there do not select pages. */
  let goingTo: DisplayPage | null = null;
  let goingTimer: ReturnType<typeof setTimeout> | null = null;
  /** The page the scroll position selected: already where it should be, not scrolled again. */
  let fromScroll: DisplayPage | null = null;

  const reduced = () => typeof window !== 'undefined' && window.matchMedia('(prefers-reduced-motion: reduce)').matches;

  function scrollTo(p: DisplayPage, instant: boolean) {
    const el = strip;
    if (!el) return;
    const left = Math.max(0, order.indexOf(p)) * el.clientWidth;
    if (Math.abs(el.scrollLeft - left) < 2) return;
    goingTo = p;
    if (goingTimer) clearTimeout(goingTimer);
    goingTimer = setTimeout(() => (goingTo = null), 1200);
    el.scrollTo({ left, behavior: instant || reduced() ? 'auto' : 'smooth' });
  }

  // The selected page (a tab, a restored page) scrolls into place; primitive dependency only.
  $effect(() => {
    const p = page;
    if (p === fromScroll) {
      fromScroll = null;
      return;
    }
    if (strip) scrollTo(p, false);
  });

  function onScroll() {
    const el = strip;
    if (!el) return;
    const at = pageAt(el.scrollLeft, el.clientWidth, order);
    if (goingTo) {
      if (at !== goingTo || Math.abs(el.scrollLeft - Math.max(0, order.indexOf(goingTo)) * el.clientWidth) > 2) return;
      goingTo = null;
    }
    if (at !== page) {
      fromScroll = at;
      onpage(at);
    }
  }

  /** The user takes over (a finger, a wheel): positions select pages again. */
  function userScroll() {
    goingTo = null;
  }

  /** The scroll came to rest: whatever page it shows is the selected one. */
  function settle() {
    goingTo = null;
    onScroll();
  }

  $effect(() => {
    const el = strip;
    if (!el) return;
    const opts = { passive: true } as const;
    el.addEventListener('touchstart', userScroll, opts);
    el.addEventListener('wheel', userScroll, opts);
    return () => {
      el.removeEventListener('touchstart', userScroll);
      el.removeEventListener('wheel', userScroll);
    };
  });

  // A resize (or turning the panel upright) keeps the shown page in place.
  $effect(() => {
    const el = strip;
    if (!el || typeof ResizeObserver === 'undefined') return;
    const ro = new ResizeObserver(() => {
      el.scrollLeft = Math.max(0, order.indexOf(page)) * el.clientWidth;
    });
    ro.observe(el);
    return () => ro.disconnect();
  });
</script>

<div bind:this={strip} {@attach keepDragsQuiet} class="td-pages flex h-full min-h-0 overflow-x-auto overflow-y-hidden" onscroll={onScroll} onscrollend={settle}>
  {#each order as p (p)}
    <div id="td-panel-{p}" role="tabpanel" aria-labelledby="td-tab-{p}" tabindex={p === page ? 0 : -1} inert={p !== page} class="td-page @container/tele focus-visible:ring-ring h-full w-full min-w-full shrink-0 px-3 py-2 outline-none focus-visible:ring-[3px] focus-visible:ring-inset">
      {@render pages[p]()}
    </div>
  {/each}
</div>

<style>
  .td-pages {
    scroll-snap-type: x mandatory;
    scroll-behavior: smooth;
    scrollbar-width: none;
    overscroll-behavior-x: contain;
    touch-action: pan-x pan-y;
  }
  .td-pages::-webkit-scrollbar {
    display: none;
  }
  .td-page {
    scroll-snap-align: start;
    scroll-snap-stop: always;
    overflow-y: auto;
    /* Contained up and down only: contained sideways too, a swipe never reaches the strip. */
    overscroll-behavior-x: auto;
    overscroll-behavior-y: contain;
    touch-action: pan-x pan-y;
    scrollbar-width: thin;
  }
  @media (prefers-reduced-motion: reduce) {
    .td-pages {
      scroll-behavior: auto;
    }
  }
</style>
