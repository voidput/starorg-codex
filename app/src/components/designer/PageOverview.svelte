<script lang="ts">
  /**
   * Every page of a screen design at once (lib/designer/pageGroups.ts `overview`): large tiles, each
   * group under its own page. The page shown has a thick edge and says "Here". It lies over the page
   * area; Escape, Back and a second press on its key close it, and focus returns to where it was.
   *
   * `history`: a paired phone's own Back closes it instead of leaving the page.
   */
  import { onMount } from 'svelte';
  import ArrowLeft from '@lucide/svelte/icons/arrow-left';
  import { panelsIn, type DesignPage } from '@/lib/designer/designs';
  import type { Look } from '@/lib/designer/look';
  import { overview } from '@/lib/designer/pageGroups';

  let { pages, current, look, name, history: byHistory = false, onpick, onclose }: {
    pages: readonly DesignPage[];
    current: string;
    look: Look;
    /** The design's name. */
    name: string;
    history?: boolean;
    onpick: (id: string) => void;
    onclose: () => void;
  } = $props();

  const uid = $props.id();
  let box = $state<HTMLDivElement | null>(null);
  /** Opaque: a look's background may be see-through, and what is under it is any colour. */
  const plate = $derived(look.colour.surface.slice(0, 7));
  const parts = $derived(overview(pages));
  const byId = $derived(new Map(pages.map((p) => [p.id, p])));
  const tiles = () => [...(box?.querySelectorAll<HTMLButtonElement>('[data-page]') ?? [])];
  const count = (p: DesignPage) => {
    const n = p.panels.flatMap(panelsIn).length;
    return n === 1 ? '1 panel' : `${n} panels`;
  };

  onMount(() => {
    const before = document.activeElement;
    (tiles().find((t) => t.dataset.page === current) ?? tiles()[0])?.focus();
    let left = false;
    const back = () => {
      left = true;
      onclose();
    };
    if (byHistory) {
      window.history.pushState({ pages: true }, '');
      window.addEventListener('popstate', back);
    }
    return () => {
      if (byHistory) {
        window.removeEventListener('popstate', back);
        if (!left) window.history.back();
      }
      if (before instanceof HTMLElement && before.isConnected) before.focus();
    };
  });

  function key(e: KeyboardEvent) {
    if (e.key === 'Escape' || e.key === 'BrowserBack') {
      // Only this closes, not the window's full screen behind it.
      e.preventDefault();
      e.stopPropagation();
      onclose();
      return;
    }
    const all = tiles();
    const i = all.indexOf(document.activeElement as HTMLButtonElement);
    if (i < 0) return;
    // Up and down: the nearest tile of the next row.
    const row = (dir: 1 | -1): number => {
      const a = all[i]!.getBoundingClientRect();
      const next = all.map((t, k) => ({ k, r: t.getBoundingClientRect() })).filter(({ r }) => (r.top - a.top) * dir > 4);
      next.sort((x, y) => (x.r.top - y.r.top) * dir || Math.abs(x.r.left - a.left) - Math.abs(y.r.left - a.left));
      return next[0]?.k ?? i;
    };
    const to = e.key === 'ArrowRight' ? i + 1 : e.key === 'ArrowLeft' ? i - 1 : e.key === 'ArrowDown' ? row(1) : e.key === 'ArrowUp' ? row(-1) : e.key === 'Home' ? 0 : e.key === 'End' ? all.length - 1 : null;
    if (to === null) return;
    e.preventDefault();
    all[Math.max(0, Math.min(all.length - 1, to))]?.focus();
  }
</script>

{#snippet tile(id: string)}
  {@const p = byId.get(id)!}
  {@const here = id === current}
  <button
    type="button"
    data-page={id}
    aria-current={here ? 'page' : undefined}
    class="flex min-h-16 min-w-0 flex-col @min-[60rem]/dv:min-h-24 @min-[60rem]/dv:px-4 justify-center rounded-md px-3 py-2 text-left outline-none focus-visible:ring-2 focus-visible:ring-offset-2"
    style:border="{here ? 3 : 1}px solid {here ? look.colour.accent : look.colour.edge}"
    style:background={plate}
    style:color={look.colour.text}
    style:--tw-ring-color={look.colour.accent}
    style:--tw-ring-offset-color={plate}
    onclick={() => onpick(id)}
  >
    <span class="line-clamp-2 text-[15px] @min-[60rem]/dv:text-[18px] leading-tight font-semibold break-words">{p.name}</span>
    <span class="text-[12px]" style:color={here ? look.colour.text : look.colour.muted}>{#if here}<strong>Here</strong>,{' '}{/if}{count(p)}</span>
  </button>
{/snippet}

<div bind:this={box} role="dialog" aria-labelledby="{uid}-h" tabindex="-1" class="absolute inset-0 z-10 overflow-y-auto overscroll-contain p-2" style:background={plate} style:touch-action="pan-y" style:color={look.colour.text} onkeydown={key} data-overview="">
  <div class="mb-2 flex items-center gap-2">
    <button type="button" class="inline-flex min-h-11 shrink-0 items-center gap-1.5 rounded-md border px-3 text-[13px] font-semibold outline-none focus-visible:ring-2" style:border-color={look.colour.edge} style:color={look.colour.text} style:--tw-ring-color={look.colour.accent} onclick={onclose}><ArrowLeft class="size-4" aria-hidden="true" /> Back</button>
    <h2 id="{uid}-h" class="min-w-0 truncate text-[15px] font-semibold">All pages<span class="sr-only"> of {name}</span></h2>
  </div>
  <div class="grid gap-3">
    {#each parts as g, i (g.pages[0])}
      {@const words = g.head ? `${byId.get(g.head)!.name}${g.shared ? ', always one press away' : ''}` : g.shared ? 'Always one press away' : parts.length > 1 ? 'Pages' : ''}
      <section aria-labelledby={words ? `${uid}-g${i}` : undefined}>
        {#if words}<h3 id="{uid}-g{i}" class="mb-1 text-[12px] font-semibold" style:color={look.colour.muted}>{words}</h3>{/if}
        <div class="grid grid-cols-[repeat(auto-fill,minmax(min(9.5rem,100%),1fr))] gap-2 @min-[60rem]/dv:grid-cols-[repeat(auto-fill,minmax(15rem,1fr))]">
          {#each g.pages as id (id)}{@render tile(id)}{/each}
        </div>
      </section>
    {/each}
  </div>
</div>
