<script lang="ts">
  /**
   * One page of a screen design drawn (docs/plans/specs/v2-panel-designer.md 5.4): its panels on
   * the 24-column, 12-row page grid in the arrangement for the screen's shape (its own, or the
   * nearest reflowed: "automatic"), each a CustomPanel in the page's look. A panel this build or
   * this user does not have draws as a box saying so. Used by the design editor, its preview
   * frames and the Cockpit viewer.
   */
  import { tick } from 'svelte';
  import CustomPanel from './CustomPanel.svelte';
  import PlaceTabs from './PlaceTabs.svelte';
  import { PAGE_ROWS, pageArrangement, panelsIn, rangesFor, shapeArrangement, type DesignPage } from '@/lib/designer/designs';
  import { openTab } from '@/lib/designer/placeTabs';
  import { openTabs } from '@/lib/designer/openTabs.svelte';
  import { missingLabel } from '@/lib/designer/packItems';
  import { SIZE_FACTOR, surfaceScale, pageHeight, warningHeight } from '@/lib/designer/fit';
  import type { Look } from '@/lib/designer/look';
  import { isBare, isMessageLine, type Panel } from '@/lib/designer/panel';
  import type { InputKind, Shape } from '@/lib/designer/shapes';
  import type { TelemetrySignals } from '@/lib/contract/telemetry';
  import type { FollowPage } from '@/lib/followPage';

  let {
    page,
    look,
    panelOf,
    input = 'pointer',
    sample = undefined,
    context = null,
    shape = undefined,
    gap = 6,
    dropped = $bindable(0),
    preview = false,
    missing = (ref) => missingLabel(null, ref),
    hidePc = undefined,
    tabsOf = undefined,
    tab = 0,
  }: {
    page: DesignPage;
    look: Look;
    panelOf: (ref: string) => Panel | null;
    input?: InputKind;
    sample?: TelemetrySignals | null;
    context?: FollowPage | null;
    /** Draw this shape's arrangement whatever the size (the editor); else the size picks it. */
    shape?: Shape;
    gap?: number;
    /** Panels the arrangement had no room for here (an automatic one on a small screen). */
    dropped?: number;
    /** The designer's drawings (buttons drawn, never pressable). */
    preview?: boolean;
    /** What to call a panel that is not there (a design knows its packs' items by name). */
    missing?: (ref: string) => string;
    /** This window hides place, destination and climb height (CustomPanel.svelte). */
    hidePc?: boolean;
    /** Where the open tabs are kept (openTabs.svelte.ts); left out: the first of each place. */
    tabsOf?: string;
    /** The tab open where none was picked; a place with fewer shows its last. */
    tab?: number;
  } = $props();

  let w = $state(0);
  let h = $state(0);
  const ranges = $derived(rangesFor(page, (ref) => panelOf(ref)?.size ?? null));
  /** Taller than the screen on a phone lying down: the page scrolls. */
  const tall = $derived(shape ? h : pageHeight(w, h));
  const arrangement = $derived(shape ? shapeArrangement(page, shape, ranges) : pageArrangement(page, w || 1920, tall || 1080, ranges));
  const byId = $derived(new Map(page.panels.map((p) => [p.id, panelsIn(p)])));
  /** Its place in the page's own list, the same in every shape: its turn in a look's palette. */
  const turnOf = $derived(new Map(page.panels.map((p, i) => [p.id, i])));
  const refsOf = (id: string) => byId.get(id) ?? [];
  /** Which tab is open, for who reads the drawing (draftSpots.ts); none without tabs. */
  const tabAt = (id: string) => (refsOf(id).length > 1 ? refsOf(id).indexOf(refOf(id)) : undefined);
  const refOf = (id: string) => openTab(refsOf(id), (tabsOf === undefined ? undefined : openTabs.get(tabsOf, id)) ?? refsOf(id)[Math.min(tab, refsOf(id).length - 1)]) ?? '';
  /** A row that is only a message line is about half as high: calm, it takes hardly any room. Not in the editor, whose grid is even. */
  const lines = $derived(shape ? [] : (arrangement?.items ?? []).filter((it) => it.h === 1 && it.w === 24).filter((it) => {
    if (refsOf(it.p).length > 1) return false;
    const p = panelOf(refOf(it.p));
    return !!p && isBare(p) && isMessageLine(p);
  }));
  const place = (it: { x: number; y: number; w: number; h: number }) => `grid-column: ${it.x + 1} / span ${it.w}; grid-row: ${it.y + 1} / span ${it.h}`;
  const rows = $derived.by(() => {
    const thin = new Set(lines.map((it) => it.y));
    return thin.size ? Array.from({ length: PAGE_ROWS }, (_, y) => `minmax(0, ${thin.has(y) ? 0.62 : 1}fr)`).join(' ') : undefined;
  });
  /** A warning's words are as large as the page's large readouts. */
  const warnPx = $derived(look.type.value_size * SIZE_FACTOR.l.value * surfaceScale(w, tall));
  /**
   * While it warns, a message line is drawn higher, over the titles of the panels below it: down to
   * where the first of them has its content, so no value and no key is ever covered. Measured, since
   * looks differ in title and frame; the grid itself never changes. The height is kept ready in
   * `--dz-warn`, and only a line that warns takes it (designer.css).
   */
  function warns(cell: HTMLElement, p: { y: number; px: number; key: unknown }) {
    let px = p.px;
    let y = p.y;
    const measure = () => {
      const own = cell.getBoundingClientRect();
      if (!own.height || !cell.offsetHeight) return;
      const zoom = own.height / cell.offsetHeight;
      const tops = below().map((e) => (e.getBoundingClientRect().top - own.top) / zoom - 2);
      cell.style.setProperty('--dz-warn', `${warningHeight(cell.offsetHeight, tops.length ? Math.min(...tops) : 0, px)}px`);
    };
    /** Where each panel of the next row begins to show something: its body, or all of it without one. */
    const below = () => [...(cell.parentElement?.children ?? [])]
      .filter((c): c is HTMLElement => c instanceof HTMLElement && Number(c.dataset.y) === y + 1)
      .map((c) => c.querySelector<HTMLElement>('.cp-body') ?? c);
    const seen = new ResizeObserver(measure);
    const watch = () => {
      seen.disconnect();
      seen.observe(cell);
      for (const e of below()) seen.observe(e);
      measure();
    };
    // After the page's other cells are in place.
    void tick().then(watch);
    return {
      update(n: { y: number; px: number; key: unknown }) {
        ({ y, px } = n);
        void tick().then(watch);
      },
      destroy: () => seen.disconnect(),
    };
  }
  $effect(() => {
    const n = arrangement?.dropped.length ?? 0;
    if (n !== dropped) dropped = n;
  });
</script>

{#snippet tile(id: string)}
  {#if refsOf(id).length > 1}
    {@const ref = refOf(id)}
    <PlaceTabs refs={refsOf(id)} open={ref} {look} {input} {panelOf} {missing} live={sample === undefined && !preview} {hidePc} {context} onopen={(r) => tabsOf !== undefined && openTabs.set(tabsOf, id, r)}>{#key ref}{@render one(id)}{/key}</PlaceTabs>
  {:else}
    {@render one(id)}
  {/if}
{/snippet}
{#snippet one(id: string)}
  {#if panelOf(refOf(id))}
    <CustomPanel panel={panelOf(refOf(id))!} {look} {input} {sample} {context} {preview} scale={surfaceScale(w, tall)} turn={turnOf.get(id) ?? 0} {hidePc} />
  {:else}
    <div class="dz-missing"><span><strong class="font-semibold">{missing(refOf(id))}</strong><br />It was deleted, its pack was removed or switched off, or it needs a newer version.</span></div>
  {/if}
{/snippet}

<div class="dz-scroll" data-scrolls={tall > h || undefined} style:background={look.colour.bg} bind:clientWidth={w} bind:clientHeight={h}>
<div class="dz-page" style:height={tall > h ? `${tall}px` : undefined} style:gap="{gap}px" style:grid-template-rows={rows} style:background={look.colour.bg} data-shape={arrangement?.shape} data-automatic={arrangement?.automatic || undefined}>
  {#each arrangement?.items ?? [] as it (`${it.p} ${refsOf(it.p).join(' ')}`)}
    {#if lines.includes(it)}
      <div class="dz-cell dz-line" data-panel-id={it.p} data-y={it.y} data-tab={tabAt(it.p)} style={place(it)} use:warns={{ y: it.y, px: warnPx, key: [arrangement, look] }}>{@render tile(it.p)}</div>
    {:else}
      <div class="dz-cell" data-panel-id={it.p} data-y={it.y} data-tab={tabAt(it.p)} style={place(it)}>{@render tile(it.p)}</div>
    {/if}
  {/each}
</div>
</div>
