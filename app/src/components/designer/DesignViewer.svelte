<script lang="ts">
  /**
   * A screen design shown live (docs/plans/specs/v2-panel-designer.md 5.4): its pages with the
   * window's live signals, in the arrangement for this window's shape now (turning a device picks
   * the other at once; nothing is saved by it), drawn in the page's look.
   *
   * Input kind of this screen (never the design's): `touch` 44 px targets, swipe between pages;
   * `pointer` page tabs with Left / Right / Home / End and Page Up / Page Down; `view` nothing
   * presses (buttons draw as their state lamps) and no page controls. The page shown is kept
   * per window (`win`) in localStorage.
   *
   * Pages under another page, pages always one press away and the row of tabs: lib/designer/pageGroups.ts.
   * Tabs that do not fit are in the overview of all pages (PageOverview.svelte), on every width.
   *
   * `embedded`: drawn inside a scrolling page (Live telemetry), not a window of its own. The page
   * tabs show with `view` input too (picking a page sends nothing to the game) and wrap instead of
   * scrolling sideways; Page Up / Page Down are left to the page's scroll; on a narrow frame, embedded
   * or not, the "Following what you do" words are for screen readers only.
   */
  import { setContext, tick, untrack, type Snippet } from 'svelte';
  import { COVERED, keepDragsQuiet, setSwipedPage } from '@/lib/cockpit/swipePage';
  import type { PageNav } from '@/lib/designer/keys';
  import ArrowLeft from '@lucide/svelte/icons/arrow-left';
  import LayoutGrid from '@lucide/svelte/icons/layout-grid';
  import PageOverview from './PageOverview.svelte';
  import { backTo, fitTabs, followAgain, goBack, isPaused, openPage, pageRow, shownPage, startView, stepView, type PageView } from '@/lib/designer/pageGroups';
  import { signals } from '@/lib/stores/signals.svelte';
  import { viewPlaces } from '@/lib/stores/viewPlaces.svelte';
  import DesignPage from './DesignPage.svelte';
  import { pageLeft, pageWithout, type Design } from '@/lib/designer/designs';
  import { isPcOnly } from '@/lib/designer/panel';
  import type { InputKind } from '@/lib/designer/shapes';
  import { nextMaker, pageLook, type MakerSeen, panelFor, swipeStep, VIEW_PAGE_KEY } from '@/lib/designer/viewer';
  import { fitMicro, forDevice, headerFor, microParts, withoutPlace } from '@/lib/designer/headers';
  import HeaderKeys from './HeaderKeys.svelte';
  import HeaderRow from './HeaderRow.svelte';
  import { missingLabel } from '@/lib/designer/packItems';
  import { designer } from '@/lib/designer/store.svelte';
  import type { FollowPage } from '@/lib/followPage';
  import { cn } from '@/lib/utils';

  let { design, win, input, theme = null, context = null, bar = undefined, embedded = false }: { design: Design; win: string; input: InputKind; /** The theme picked for this place (lib/designer/viewer.ts `pageLook`); null: the design's own look. */ theme?: string | null; context?: FollowPage | null; bar?: Snippet; /** Inside a scrolling page: see above. */ embedded?: boolean } = $props();

  const uid = $props.id();
  /** The window's own switch for place, destination and climb height: never the design's. */
  const places = $derived(viewPlaces(win));
  function readPage(): number {
    try {
      const n = Number(localStorage.getItem(VIEW_PAGE_KEY(win, design.id)));
      return Number.isInteger(n) && n >= 0 ? n : 0;
    } catch {
      return 0;
    }
  }
  // Page logic (section 8): the page follows the design's rules; a page picked by hand pauses
  // following until what you do changes, or "Follow again".
  const ids = $derived(design.pages.map((p) => p.id));
  /** No page controls while the page follows: a shared page opened there would never go (pageGroups.ts). */
  const loose = $derived(input === 'view' && !embedded && !!design.logic?.on);
  let view = $state.raw<PageView>(untrack(() => startView(design.pages, design.pages[Math.min(readPage(), design.pages.length - 1)]?.id ?? design.pages[0]!.id, loose)));
  /** "Page follow" was switched off in this window (an app switch): the page stays until it is on again. Not kept: a window opens following. */
  let held = $state(false);
  /** Held, and somebody can undo it: a window without page controls has no "Follow again", so it always follows. */
  const stopped = $derived(held && !loose);
  $effect(() => signals.hold());
  $effect(() => {
    const l = design.logic;
    const values = signals.liveRule;
    const now = signals.now;
    const pages = ids;
    const free = loose;
    if (!l || stopped) return;
    untrack(() => {
      const next = stepView(view, l, values, pages, now, free);
      if (next !== view) view = next;
    });
  });
  const following = $derived(!!design.logic?.on);
  const pi = $derived(Math.max(0, ids.indexOf(shownPage(view, design.pages))));
  const row = $derived(pageRow(design.pages, ids[pi]!));
  const above = $derived(backTo(view, design.pages));
  const paused = $derived(isPaused(view));
  const nameOf = (id: string | null) => design.pages.find((p) => p.id === id)?.name ?? '';
  let all = $state(false);
  $effect(() => {
    if (all) window.dispatchEvent(new Event(COVERED));
  });
  // The maker of the ship being flown, for a design that follows it (kept on foot, forgotten with the stream).
  let maker = $state.raw<MakerSeen | null>(null);
  $effect(() => {
    const latest = signals.latest;
    untrack(() => (maker = nextMaker(maker, latest)));
  });
  const look = $derived(pageLook(design, pi, designer.looks, maker, theme));
  const panelOf = (ref: string) => panelFor(ref, designer.panels);
  /** A paired device is never sent place, destination and climb height: panels of nothing else are left out there. */
  const pcOnly = (ref: string) => {
    const p = panelOf(ref);
    return !!p && isPcOnly(p);
  };
  const page = $derived(win === 'device' ? pageWithout(design.pages[pi]!, pcOnly) : design.pages[pi]!);
  /** The header row set for this window, over every page. Not inside a page of the app: it has its own controls. */
  const header = $derived.by(() => {
    const p = embedded ? null : headerFor(designer.data.headers, win, designer.panels);
    return !p ? null : win === 'device' ? forDevice(p) : places.on ? p : withoutPlace(p);
  });
  let vw = $state(0);
  let vh = $state(0);
  /** App switches: small keys in the bar of the tabs, no row. */
  const micro = $derived(header && microParts(header));
  const keys = $derived(micro && vw ? fitMicro(micro, vw, input === 'touch' ? 44 : 30) : null);
  /** Its key says it and follows again: no words beside it. */
  const followKey = $derived(!!keys?.some((e) => e.kind === 'app_switch' && e.switch === 'page_follow'));
  const missing = (ref: string) => missingLabel(design, ref);
  const controls = $derived((input !== 'view' || embedded) && design.pages.length > 1);
  let tabs = $state<HTMLDivElement | null>(null);
  let dropped = $state(0);

  // The tabs that fit; the others are hidden, still measured, and in the overview.
  let room = $state(0);
  const widths = $state<Record<string, number>>({});
  const GAP = $derived(input === 'touch' ? 8 : 4);
  const fit = $derived.by(() => {
    if (embedded || !room) return new Set(row.tabs);
    const keep = row.tabs.flatMap((id, i) => (row.shared.has(id) ? [i] : []));
    return new Set(fitTabs(row.tabs.map((id) => widths[id] ?? 0), GAP, room, row.tabs.indexOf(ids[pi]!), keep).map((i) => row.tabs[i]!));
  });
  const more = $derived(row.tabs.length - fit.size);

  let root = $state<HTMLDivElement | null>(null);
  let area = $state<HTMLDivElement | null>(null);
  /** The focus back on what had it, once the page is drawn and no longer inert; else on the tab shown, else on the page. */
  const refocus = (before: Element | null) =>
    void tick().then(() => {
      if (!root || (document.activeElement !== root && root.contains(document.activeElement))) return;
      for (const el of [before, tabs?.querySelector('[aria-selected=true]'), area]) {
        if (el instanceof HTMLElement && el.isConnected) el.focus({ preventScroll: true });
        if (el && document.activeElement === el) return;
      }
    });
  /** While the overview is open these close it, wherever in this view the focus is, and nothing behind it. */
  function closeAll(e: KeyboardEvent) {
    if (!all || (e.key !== 'Escape' && e.key !== 'BrowserBack')) return;
    if (e.target !== document.body && !root?.contains(e.target as Node)) return;
    e.preventDefault();
    e.stopPropagation();
    all = false;
  }

  /** The page shown, by the player's own hand. */
  function show(next: PageView) {
    // The key pressed may go with its page. (Out of the overview: `refocus` by itself.)
    if (!all && root?.contains(document.activeElement)) refocus(null);
    view = next;
    all = false;
    try {
      localStorage.setItem(VIEW_PAGE_KEY(win, design.id), String(ids.indexOf(shownPage(next, design.pages))));
    } catch {
      /* remembered while open only */
    }
  }
  function open(id: string | undefined, focus = false) {
    if (id === undefined) return;
    show(openPage(view, design.pages, id, design.logic, signals.liveRule));
    if (focus) void tick().then(() => tabs?.querySelector<HTMLButtonElement>(`#${CSS.escape(`${uid}-tab-${ids.indexOf(id)}`)}`)?.focus());
  }
  const back = () => show(goBack(view, design.pages, design.logic, signals.liveRule));
  const again = () => {
    held = false;
    refocus(null);
    view = followAgain(view);
    all = false;
  };
  /** The next (1) or previous (-1) page of this level; the ends stay. */
  const step = (by: number) => open(row.order[row.order.indexOf(ids[pi]!) + by]);
  // Page buttons on a panel: they move between this design's pages on every screen, a view-only one
  // too (nothing goes to the game). Only a press calls these.
  setContext('cockpit-pages', (): PageNav => ({
    pages: design.pages,
    current: pi,
    paused,
    follows: following,
    go: (i) => open(ids[i]),
    follow: again,
    order: row.order.map((id) => ids.indexOf(id)),
    near: row.parent === null ? [] : row.order.map((id) => ids.indexOf(id)),
    above: above === null ? null : nameOf(above),
    back,
    open: all,
    overview: () => (all = !all),
    held: stopped,
    hold: () => (held = true),
  }));
  function tabKey(e: KeyboardEvent) {
    const list = row.tabs;
    const i = list.indexOf(ids[pi]!);
    const to = e.key === 'ArrowRight' ? i + 1 : e.key === 'ArrowLeft' ? i - 1 : e.key === 'Home' ? 0 : e.key === 'End' ? list.length - 1 : null;
    if (to === null) return;
    e.preventDefault();
    open(list[Math.max(0, Math.min(list.length - 1, to))], true);
  }
  function pageKey(e: KeyboardEvent) {
    if (!controls || embedded || all) return;
    if (e.key === 'PageDown') {
      e.preventDefault();
      step(1);
    } else if (e.key === 'PageUp') {
      e.preventDefault();
      step(-1);
    }
  }

  setSwipedPage();
  // Swipe between pages on touch (a horizontal fling or a drag past a fifth of the width).
  let start: { x: number; y: number; t: number; id: number } | null = null;
  function down(e: PointerEvent) {
    if (!controls || all || e.pointerType !== 'touch') return;
    start = { x: e.clientX, y: e.clientY, t: e.timeStamp, id: e.pointerId };
  }
  function up(e: PointerEvent) {
    const s = start;
    start = null;
    // Prevented: an indicator's or key's hold was ready under this finger (holdPress.svelte.ts `swiped`), so it is no swipe.
    if (!s || s.id !== e.pointerId || e.defaultPrevented) return;
    const by = swipeStep(e.clientX - s.x, e.clientY - s.y, (e.currentTarget as HTMLElement).clientWidth, e.timeStamp - s.t);
    if (by) step(by);
  }
</script>

<svelte:window onkeydowncapture={closeAll} />

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div bind:this={root} class="dz-view @container/dv flex h-full min-h-0 flex-col" style:background={look.colour.bg} onkeydown={pageKey} bind:clientWidth={vw} bind:clientHeight={vh}>
  {#if controls || bar || keys}
    <div class={cn('flex shrink-0 items-center gap-2 px-2 py-1.5', input === 'touch' && 'py-2')} style:background="color-mix(in srgb, {look.colour.surface.slice(0, 7)} 85%, transparent)" style:color={look.colour.text}>
      {#if controls}
        {#if above !== null}
          <button type="button" class={cn('inline-flex shrink-0 items-center justify-center gap-1 rounded-md border px-2 text-[13px] font-semibold outline-none focus-visible:ring-2', input === 'touch' ? 'min-h-11 min-w-11' : 'min-h-8')} style:border-color={look.colour.edge} style:color={look.colour.text} aria-label="Back to {nameOf(above)}" title="Back to {nameOf(above)}" onclick={back}><ArrowLeft class="size-4" aria-hidden="true" /><span class="max-w-28 truncate @max-[30rem]/dv:hidden">{nameOf(above)}</span></button>
        {/if}
        <div bind:this={tabs} bind:clientWidth={room} role="tablist" tabindex="-1" aria-label={row.parent === null ? `Pages of ${design.name}` : `Pages of ${nameOf(row.parent)}`} class={cn('relative flex min-w-11 flex-1', input === 'touch' ? 'gap-2' : 'gap-1', embedded ? 'flex-wrap' : 'overflow-clip [overflow-clip-margin:4px]')} onkeydown={tabKey}>
          {#each row.tabs as id (id)}
            {@const i = ids.indexOf(id)}
            {@const n = design.pages.filter((p) => p.parent === id).length}
            {@const kept = row.shared.has(id)}
            <button
              type="button"
              role="tab"
              id="{uid}-tab-{i}"
              bind:offsetWidth={widths[id]}
              aria-selected={pi === i}
              aria-controls="{uid}-page"
              tabindex={pi === i ? 0 : -1}
              class={cn('max-w-full shrink-0 truncate rounded-md border px-3 text-[13px] font-semibold outline-none focus-visible:ring-2 focus-visible:ring-offset-1', input === 'touch' ? 'min-h-11 min-w-11' : 'min-h-8', !fit.has(id) && 'invisible absolute')}
              style:border-color={pi === i ? look.colour.accent : kept ? look.colour.edge : 'transparent'}
              style:background={pi === i ? look.colour.accent : 'transparent'}
              style:color={pi === i ? look.colour.on_accent : look.colour.text}
              onclick={() => open(id)}
            >
              {nameOf(id)}{#if n}<span class="ml-1.5 text-[11px]" aria-hidden="true">+{n}</span><span class="sr-only">, {n} {n === 1 ? 'page' : 'pages'} under it</span>{/if}
            </button>
          {/each}
        </div>
        <button type="button" class={cn('inline-flex shrink-0 items-center justify-center gap-1 rounded-md border px-2 text-[12px] font-semibold outline-none focus-visible:ring-2', input === 'touch' ? 'min-h-11 min-w-11' : 'min-h-8 min-w-8')} style:border-color={all ? look.colour.accent : look.colour.edge} style:color={look.colour.text} aria-label={more ? `All pages, ${more} more than the tabs show` : 'All pages'} title="All pages" aria-haspopup="dialog" aria-expanded={all} onclick={() => (all = !all)}><LayoutGrid class="size-4" aria-hidden="true" />{#if more}<span aria-hidden="true">+{more}</span>{/if}</button>
      {:else}
        <span class="min-w-0 flex-1 truncate text-[13px] font-semibold">{design.name}{design.pages.length > 1 ? `: ${page.name}` : ''}</span>
      {/if}
      {#if following && controls}
        {#if followKey}
          <span class="sr-only" role="status">{stopped ? 'Following is off' : paused ? 'Following paused' : 'Following what you do'}</span>
        {:else if paused || stopped}
          <span class="shrink-0 text-[12px] @max-[48rem]/dv:sr-only" style:color={look.colour.muted} role="status">{stopped ? 'Following is off' : view.over === null ? 'Following paused' : 'This page stays'}</span>
          <button type="button" class="shrink-0 rounded-md border px-2.5 text-[12.5px] font-semibold outline-none focus-visible:ring-2 {input === 'touch' ? 'min-h-11' : 'min-h-8'}" style:border-color={look.colour.accent} style:color={look.colour.text} onclick={again}>Follow again</button>
        {:else}
          <span class="shrink-0 text-[12px] @max-[48rem]/dv:sr-only" style:color={look.colour.muted} role="status">Following what you do</span>
        {/if}
      {/if}
      {#if keys}<HeaderKeys parts={keys} {look} {input} />{/if}
      {#if bar}{@render bar()}{/if}
    </div>
  {/if}
  {#if header && !micro && vw}<HeaderRow panel={header} {look} {input} {context} w={vw} h={vh} hidePc={!places.on} />{/if}
  <div class="relative min-h-0 flex-1">
  <div {@attach keepDragsQuiet} bind:this={area} tabindex="-1" id="{uid}-page" inert={all} role={controls ? 'tabpanel' : 'region'} aria-label={page.name} aria-labelledby={controls ? `${uid}-tab-${pi}` : undefined} class="h-full p-1.5 outline-none" style:touch-action={controls && input === 'touch' ? 'pan-y' : undefined} onpointerdown={down} onpointerup={up} onpointercancel={() => (start = null)}>
    <DesignPage {page} {look} {panelOf} {input} {context} {missing} gap={input === 'touch' ? 8 : 6} hidePc={!places.on} tabsOf="{win}|{design.id}|{page.id}" bind:dropped />
  </div>
  {#if all}<PageOverview pages={win === 'device' ? design.pages.map((p) => pageLeft(p, pcOnly)) : design.pages} current={ids[pi]!} {look} name={design.name} history={win === 'device'} onpick={(id) => open(id)} onclose={() => (all = false)} onclosed={refocus} />{/if}
  </div>
  {#if dropped}
    <p class="shrink-0 px-2 pb-1.5 text-[12px]" style:color={look.colour.muted} role="status">{dropped} {dropped === 1 ? 'panel does' : 'panels do'} not fit this screen's shape. Arrange this shape in Overlays & screens > Designer > Screens.</p>
  {/if}
</div>
