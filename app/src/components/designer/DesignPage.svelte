<script lang="ts">
  /**
   * One page of a screen design drawn (docs/plans/specs/v2-panel-designer.md 5.4): its panels on
   * the 24-column, 12-row page grid in the arrangement for the screen's shape (its own, or the
   * nearest reflowed: "automatic"), each a CustomPanel in the page's look. A panel this build or
   * this user does not have draws as a box saying so. Used by the design editor, its preview
   * frames and the Cockpit viewer.
   */
  import CustomPanel from './CustomPanel.svelte';
  import { PAGE_ROWS, pageArrangement, rangesFor, shapeArrangement, type DesignPage } from '@/lib/designer/designs';
  import { missingLabel } from '@/lib/designer/packItems';
  import { surfaceScale, pageHeight } from '@/lib/designer/fit';
  import type { Look } from '@/lib/designer/look';
  import { isBare, type Panel } from '@/lib/designer/panel';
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
  } = $props();

  let w = $state(0);
  let h = $state(0);
  const ranges = $derived(rangesFor(page, (ref) => panelOf(ref)?.size ?? null));
  /** Taller than the screen on a phone lying down: the page scrolls. */
  const tall = $derived(shape ? h : pageHeight(w, h));
  const arrangement = $derived(shape ? shapeArrangement(page, shape, ranges) : pageArrangement(page, w || 1920, tall || 1080, ranges));
  const byId = $derived(new Map(page.panels.map((p) => [p.id, p.panel])));
  const refOf = (id: string) => byId.get(id) ?? '';
  /** A row that is only a message line is about half as high: calm, it takes hardly any room. Not in the editor, whose grid is even. */
  const rows = $derived.by(() => {
    if (shape) return undefined;
    const thin = new Set((arrangement?.items ?? []).filter((it) => it.h === 1 && it.w === 24).filter((it) => {
      const p = panelOf(refOf(it.p));
      return !!p && isBare(p) && p.elements[0]!.kind === 'banner';
    }).map((it) => it.y));
    return thin.size ? Array.from({ length: PAGE_ROWS }, (_, y) => `minmax(0, ${thin.has(y) ? 0.62 : 1}fr)`).join(' ') : undefined;
  });
  $effect(() => {
    const n = arrangement?.dropped.length ?? 0;
    if (n !== dropped) dropped = n;
  });
</script>

<div class="dz-scroll" data-scrolls={tall > h || undefined} style:background={look.colour.bg} bind:clientWidth={w} bind:clientHeight={h}>
<div class="dz-page" style:height={tall > h ? `${tall}px` : undefined} style:gap="{gap}px" style:grid-template-rows={rows} style:background={look.colour.bg} data-shape={arrangement?.shape} data-automatic={arrangement?.automatic || undefined}>
  {#each arrangement?.items ?? [] as it (`${it.p} ${refOf(it.p)}`)}
    <div class="dz-cell" style:grid-column="{it.x + 1} / span {it.w}" style:grid-row="{it.y + 1} / span {it.h}">
      {#if panelOf(refOf(it.p))}
        <CustomPanel panel={panelOf(refOf(it.p))!} {look} {input} {sample} {context} {preview} scale={surfaceScale(w, tall)} />
      {:else}
        <div class="dz-missing"><span><strong class="font-semibold">{missing(refOf(it.p))}</strong><br />It was deleted, its pack was removed or switched off, or it needs a newer version.</span></div>
      {/if}
    </div>
  {/each}
</div>
</div>
