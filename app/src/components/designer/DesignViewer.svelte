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
   * `embedded`: drawn inside a scrolling page (Live telemetry), not a window of its own. The page
   * tabs show with `view` input too (picking a page sends nothing to the game) and wrap instead of
   * scrolling sideways; Page Up / Page Down are left to the page's scroll; on a narrow frame the
   * "Following what you do" words are for screen readers only.
   */
  import { setContext, untrack, type Snippet } from 'svelte';
  import type { PageNav } from '@/lib/designer/keys';
  import { followStep, pickPage, resumeFollow, startFollow, type FollowState } from '@/lib/designer/pageLogic';
  import { signals } from '@/lib/stores/signals.svelte';
  import { viewPlaces } from '@/lib/stores/viewPlaces.svelte';
  import DesignPage from './DesignPage.svelte';
  import { pageWithout, type Design } from '@/lib/designer/designs';
  import { isPcOnly } from '@/lib/designer/panel';
  import type { InputKind } from '@/lib/designer/shapes';
  import { nextMaker, pageLook, type MakerSeen, panelFor, stepPage, swipeStep, VIEW_PAGE_KEY } from '@/lib/designer/viewer';
  import { headerFor, withoutPlace } from '@/lib/designer/headers';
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
  let follow = $state.raw<FollowState>(startFollow(untrack(() => design.pages[Math.min(readPage(), design.pages.length - 1)]?.id ?? design.pages[0]!.id)));
  /** "Page follow" was switched off in this window (an app switch): the page stays until it is on again. Not kept: a window opens following. */
  let held = $state(false);
  const resume = () => {
    held = false;
    follow = resumeFollow(follow);
  };
  $effect(() => signals.hold());
  $effect(() => {
    const l = design.logic;
    const values = signals.liveRule;
    const now = signals.now;
    const pages = ids;
    if (!l || held) return;
    untrack(() => {
      const next = followStep(follow, l, values, pages, now);
      if (next !== follow) follow = next;
    });
  });
  const following = $derived(!!design.logic?.on);
  const pi = $derived(Math.max(0, ids.indexOf(follow.shown)));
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
    return p && (win === 'device' || !places.on) ? withoutPlace(p) : p;
  });
  let vw = $state(0);
  let vh = $state(0);
  const missing = (ref: string) => missingLabel(design, ref);
  const controls = $derived((input !== 'view' || embedded) && design.pages.length > 1);
  let tabs = $state<HTMLDivElement | null>(null);
  let dropped = $state(0);

  function go(n: number, focus = false) {
    const index = stepPage(n, 0, design.pages.length);
    const id = ids[index]!;
    follow = design.logic ? pickPage(follow, id, design.logic, signals.liveRule) : { ...follow, shown: id };
    try {
      localStorage.setItem(VIEW_PAGE_KEY(win, design.id), String(index));
    } catch {
      /* remembered while open only */
    }
    if (focus) tabs?.querySelector<HTMLButtonElement>(`#${CSS.escape(`${uid}-tab-${index}`)}`)?.focus();
  }
  // Page buttons on a panel: they move between this design's pages on every screen, a view-only one
  // too (nothing goes to the game). Only a press calls these.
  setContext('cockpit-pages', (): PageNav => ({
    pages: design.pages,
    current: pi,
    paused: !!follow.paused,
    follows: following,
    go: (i) => go(i),
    follow: resume,
    held,
    hold: () => (held = true),
  }));
  function tabKey(e: KeyboardEvent) {
    const n = design.pages.length;
    const to = e.key === 'ArrowRight' ? pi + 1 : e.key === 'ArrowLeft' ? pi - 1 : e.key === 'Home' ? 0 : e.key === 'End' ? n - 1 : null;
    if (to === null) return;
    e.preventDefault();
    go(to, true);
  }
  function pageKey(e: KeyboardEvent) {
    if (!controls || embedded) return;
    if (e.key === 'PageDown') {
      e.preventDefault();
      go(pi + 1);
    } else if (e.key === 'PageUp') {
      e.preventDefault();
      go(pi - 1);
    }
  }

  // Swipe between pages on touch (a horizontal fling or a drag past a fifth of the width).
  let start: { x: number; y: number; t: number; id: number } | null = null;
  function down(e: PointerEvent) {
    if (!controls || e.pointerType !== 'touch') return;
    start = { x: e.clientX, y: e.clientY, t: e.timeStamp, id: e.pointerId };
  }
  function up(e: PointerEvent) {
    const s = start;
    start = null;
    if (!s || s.id !== e.pointerId) return;
    const step = swipeStep(e.clientX - s.x, e.clientY - s.y, (e.currentTarget as HTMLElement).clientWidth, e.timeStamp - s.t);
    if (step) go(pi + step);
  }
</script>

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div class="dz-view @container/dv flex h-full min-h-0 flex-col" style:background={look.colour.bg} onkeydown={pageKey} bind:clientWidth={vw} bind:clientHeight={vh}>
  {#if controls || bar}
    <div class={cn('flex shrink-0 items-center gap-2 px-2 py-1.5', input === 'touch' && 'py-2')} style:background="color-mix(in srgb, {look.colour.surface.slice(0, 7)} 85%, transparent)" style:color={look.colour.text}>
      {#if controls}
        <div bind:this={tabs} role="tablist" tabindex="-1" aria-label="Pages of {design.name}" class={cn('flex min-w-0 flex-1', input === 'touch' ? 'gap-2' : 'gap-1', embedded ? 'flex-wrap' : 'overflow-x-auto')} onkeydown={tabKey}>
          {#each design.pages as p, i (p.id)}
            <button
              type="button"
              role="tab"
              id="{uid}-tab-{i}"
              aria-selected={pi === i}
              aria-controls="{uid}-page"
              tabindex={pi === i ? 0 : -1}
              class={cn('shrink-0 rounded-md border px-3 text-[13px] font-semibold outline-none focus-visible:ring-2 focus-visible:ring-offset-1', input === 'touch' ? 'min-h-11 min-w-11' : 'min-h-8')}
              style:border-color={pi === i ? look.colour.accent : 'transparent'}
              style:background={pi === i ? look.colour.accent : 'transparent'}
              style:color={pi === i ? look.colour.on_accent : look.colour.text}
              onclick={() => go(i)}
            >
              {p.name}
            </button>
          {/each}
        </div>
      {:else}
        <span class="min-w-0 flex-1 truncate text-[13px] font-semibold">{design.name}{design.pages.length > 1 ? `: ${page.name}` : ''}</span>
      {/if}
      {#if following && controls}
        {#if follow.paused || held}
          <span class="shrink-0 text-[12px]" style:color={look.colour.muted} role="status">{held ? 'Following is off' : 'Following paused'}</span>
          <button type="button" class="shrink-0 rounded-md border px-2.5 text-[12.5px] font-semibold outline-none focus-visible:ring-2 {input === 'touch' ? 'min-h-11' : 'min-h-8'}" style:border-color={look.colour.accent} style:color={look.colour.text} onclick={resume}>Follow again</button>
        {:else}
          <span class={cn('shrink-0 text-[12px]', embedded && '@max-[48rem]/dv:sr-only')} style:color={look.colour.muted} role="status">Following what you do</span>
        {/if}
      {/if}
      {#if bar}{@render bar()}{/if}
    </div>
  {/if}
  {#if header && vw}<HeaderRow panel={header} {look} {input} {context} w={vw} h={vh} hidePc={!places.on} />{/if}
  <div id="{uid}-page" role={controls ? 'tabpanel' : 'region'} aria-label={page.name} aria-labelledby={controls ? `${uid}-tab-${pi}` : undefined} class="min-h-0 flex-1 p-1.5" style:touch-action={controls && input === 'touch' ? 'pan-y' : undefined} onpointerdown={down} onpointerup={up} onpointercancel={() => (start = null)}>
    <DesignPage {page} {look} {panelOf} {input} {context} {missing} gap={input === 'touch' ? 8 : 6} hidePc={!places.on} bind:dropped />
  </div>
  {#if dropped}
    <p class="shrink-0 px-2 pb-1.5 text-[12px]" style:color={look.colour.muted} role="status">{dropped} {dropped === 1 ? 'panel does' : 'panels do'} not fit this screen's shape. Arrange this shape in Overlays & screens > Designer > Screens.</p>
  {/if}
</div>
