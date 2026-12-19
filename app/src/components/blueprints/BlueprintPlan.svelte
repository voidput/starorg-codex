<script lang="ts">
  /**
   * Plan view: a compact list on the left (windowed; arrow keys move the selection) and "How to
   * get it" on the right for the selected blueprint: the shared detail, then the rest of its
   * type, still-to-get first. With nothing selected the right side sums up the list and says how
   * to pick; it never previews a row on its own.
   */
  import { tick } from 'svelte';
  import Table from '@lucide/svelte/icons/table';
  import X from '@lucide/svelte/icons/x';
  import { Button } from '@/components/ui/button';
  import VirtualList from '@/components/common/VirtualList.svelte';
  import AwardBadge, { TONE_VAR } from './AwardBadge.svelte';
  import BlueprintDetail from './BlueprintDetail.svelte';
  import BlueprintHead from './BlueprintHead.svelte';
  import Hl from './Hl.svelte';
  import OwnMark from './OwnMark.svelte';
  import { earnFor, makerLabel, sourceText } from '@/lib/bpfinder';
  import { rowMeta } from '@/lib/bpdetail';
  import { WHERE_FROM, awardTag, listSummary, missionsOf, ownState, ownersOf, relatives, relativesLabel, shownRoute, stepKey, tallyText, type BpView, type FinderCtx } from '@/lib/bpviews';
  import type { BlueprintRow } from '@/lib/contract/types';
  import { fmtDate } from '@/lib/format';
  import { cn } from '@/lib/utils';

  let {
    ctx,
    rows,
    inView,
    selected,
    onselect,
    onjump,
    onview,
    listKey,
    class: className = '',
  }: {
    ctx: FinderCtx;
    rows: BlueprintRow[];
    /** Every blueprint in view (the rest of a type is not narrowed by the search). */
    inView: BlueprintRow[];
    selected: string | null;
    onselect: (key: string | null) => void;
    onjump: (key: string) => void;
    onview: (v: BpView) => void;
    listKey: string;
    class?: string;
  } = $props();

  const ROW = 58;
  const cur = $derived(selected === null ? null : (rows.find((r) => r.key === selected) ?? null));
  const idx = $derived(selected === null ? -1 : rows.findIndex((r) => r.key === selected));
  let revealSeq = $state(0);
  let listEl = $state<HTMLElement | null>(null);
  // Show the selection in the list when this view opens with one (and after a jump).
  let lastSel: string | null = null;
  $effect(() => {
    const s = selected;
    if (s === lastSel) return;
    lastSel = s;
    if (idx >= 0) revealSeq++;
  });

  async function focusKey(key: string) {
    await tick();
    for (let k = 0; k < 4; k++) {
      const el = listEl?.querySelector<HTMLElement>(`[data-key="${CSS.escape(key)}"]`);
      if (el) return el.focus();
      await new Promise((r) => requestAnimationFrame(() => r(null)));
    }
  }
  function onkeydown(e: KeyboardEvent) {
    const page = Math.max(1, Math.floor((listEl?.clientHeight ?? ROW * 10) / ROW) - 1);
    const d = e.key === 'ArrowDown' ? 1 : e.key === 'ArrowUp' ? -1 : e.key === 'PageDown' ? page : e.key === 'PageUp' ? -page : e.key === 'Home' ? -rows.length : e.key === 'End' ? rows.length : 0;
    if (!d) return;
    e.preventDefault();
    const k = stepKey(rows, selected, d);
    if (k === null) return;
    onselect(k);
    void focusKey(k);
  }
  /** Down from the search: to the selected row, or the first. */
  export function focusFirst() {
    const k = selected ?? rows[0]?.key;
    if (!k) return;
    if (!selected) onselect(k);
    revealSeq++;
    void focusKey(k);
  }

  const REL_MAX = 24;
  let relAll = $state<string | null>(null);
  const rel = $derived(cur ? relatives(inView, cur, ctx, ctx.earnChans) : []);
  const relOwned = $derived(cur ? inView.filter((x) => x.kind === cur.kind && (cur.type_label === null || x.type_label === cur.type_label) && ownState(x, ctx) === 'owned').length : 0);
  const sum = $derived(listSummary(rows, ctx, ctx.earnChans));

  /** The second line of a list row: why the search found it, who owns it (Owned), or what it is. */
  function sub(r: BlueprintRow): { via: string | null; text: string } {
    const way = shownRoute(ctx.data, r, ctx.search, ctx.earnChans);
    if (way.via && way.route?.mission) return { via: way.route.mission.title ?? way.route.mission.record, text: '' };
    if (ctx.mode === 'owned') {
      const o = ownersOf(r, ctx).find((x) => x.picked && !x.maybe);
      if (o) return { via: null, text: [o.name, o.acquired ? `since ${fmtDate(o.acquired)}` : o.sources.map(sourceText).join(', ')].filter(Boolean).join(' · ') };
    }
    return { via: null, text: [r.type_label, r.size !== null ? `S${r.size}` : r.class, r.grade, r.manufacturer ? makerLabel(r) : null].filter(Boolean).join(' · ') || rowMeta(r) };
  }
</script>

<div class={cn('min-h-0 @container', className)}>
<div class="bg-card grid h-full min-h-0 grid-cols-1 grid-rows-[minmax(12rem,40%)_minmax(0,1fr)] overflow-hidden rounded-lg border @min-[44rem]:grid-cols-[minmax(16rem,22rem)_minmax(0,1fr)] @min-[44rem]:grid-rows-1">
  <div bind:this={listEl} class="min-h-0 border-b @min-[44rem]:border-r @min-[44rem]:border-b-0">
    <VirtualList items={rows} rowHeight={ROW} key={(r) => r.key} label="Blueprints" resetKey={listKey} reveal={idx} revealKey={revealSeq} {onkeydown} class="h-full">
      {#snippet row(r)}
        {@const on = r.key === selected}
        {@const st = ownState(r, ctx)}
        {@const way = shownRoute(ctx.data, r, ctx.search, ctx.earnChans)}
        {@const tag = awardTag(way.route, way.known)}
        {@const n = missionsOf(r, ctx.earnChans)}
        {@const s = sub(r)}
        <button
          type="button"
          data-key={r.key}
          aria-current={on ? 'true' : undefined}
          tabindex={on || (selected === null && r === rows[0]) ? 0 : -1}
          class={cn(
            'focus-visible:ring-ring/60 grid h-full w-full grid-cols-[1.1rem_minmax(0,1fr)_auto] items-center gap-x-2.5 gap-y-0.5 border-b px-3 text-left outline-none focus-visible:ring-2 focus-visible:ring-inset',
            on ? 'bg-primary/11 shadow-[inset_3px_0_0_var(--primary)]' : 'hover:bg-accent/45',
          )}
          onclick={() => onselect(on ? null : r.key)}
        >
          <span class="row-span-2"><OwnMark state={st === 'maybe' ? 'none' : st} /></span>
          <span class="min-w-0 truncate text-[13px] font-semibold"><Hl text={r.name} q={ctx.search} /></span>
          <span class="row-span-2 flex flex-col items-end gap-1">
            <span class="flex items-center gap-1">{#if st === 'maybe'}<OwnMark state="maybe" />{/if}<AwardBadge tone={tag.tone} label={tag.label} hint={tag.hint} /></span>
            <span class="text-muted-foreground font-mono text-[10.5px]">{n === null ? 'not known' : `${n} mission${n === 1 ? '' : 's'}`}</span>
          </span>
          <span class="text-muted-foreground min-w-0 truncate text-[11.5px]">{#if s.via}via <span class="text-foreground/80"><Hl text={s.via} q={ctx.search} /></span>{:else}<Hl text={s.text} q={ctx.search} />{/if}</span>
        </button>
      {/snippet}
    </VirtualList>
  </div>

  <div class="min-h-0 overflow-y-auto bg-[linear-gradient(180deg,color-mix(in_srgb,var(--primary)_4%,var(--card)),var(--card)_180px)] px-5 pt-4 pb-6">
    {#if cur}
      <div class="grid gap-4">
        <BlueprintHead {ctx} row={cur} id="bp-plan-title">
          {#snippet actions()}
            <Button variant="outline" size="sm" onclick={() => onview('table')}><Table aria-hidden="true" /> Show in Table</Button>
            <Button variant="ghost" size="icon-sm" aria-label="Close" title="Close (Esc)" onclick={() => onselect(null)}><X aria-hidden="true" /></Button>
          {/snippet}
        </BlueprintHead>
        <BlueprintDetail {ctx} row={cur} {onjump} />
        {#if rel.length}
          <section class="grid gap-2" aria-labelledby="bp-plan-rel">
            <h3 id="bp-plan-rel" class="text-muted-foreground flex items-center gap-2 font-mono text-[10.5px] font-semibold tracking-[0.12em] uppercase">
              Rest of {relativesLabel(cur)}
              <span class="font-sans text-[11.5px] font-normal tracking-normal normal-case">{relOwned} of {rel.length + 1} owned</span>
              <span class="bg-border h-px flex-1" aria-hidden="true"></span>
            </h3>
            <div class="grid grid-cols-[repeat(auto-fill,minmax(15rem,1fr))] gap-1.5">
              {#each relAll === cur.key ? rel : rel.slice(0, REL_MAX) as x (x.key)}
                {@const st = ownState(x, ctx)}
                {@const w = awardTag(shownRoute(ctx.data, x, '', ctx.earnChans).route, earnFor(x, ctx.earnChans) !== null)}
                <button type="button" class="hover:border-input focus-visible:ring-ring/60 bg-background/30 flex min-w-0 items-center gap-2 rounded-lg border px-2.5 py-1.5 text-left outline-none focus-visible:ring-2" onclick={() => onjump(x.key)}>
                  {#if st === 'maybe'}<OwnMark state="maybe" />{:else}<OwnMark state={st} />{/if}
                  <span class="min-w-0 flex-1 truncate text-[12.5px]">{x.name}</span>
                  {#if st !== 'owned'}<AwardBadge tone={w.tone} label={w.label} hint={w.hint} />{/if}
                </button>
              {/each}
            </div>
            {#if rel.length > REL_MAX && relAll !== cur.key}
              <div><Button variant="ghost" size="sm" onclick={() => (relAll = cur.key)}>Show all {rel.length}</Button></div>
            {/if}
          </section>
        {/if}
      </div>
    {:else}
      <div class="mx-auto grid max-w-lg gap-4 pt-10 text-center">
        <div class="grid gap-1">
          <h2 class="text-[15px] font-semibold">Pick a blueprint to plan</h2>
          <p class="text-muted-foreground text-[12.5px]">Choose one on the left (or press Down from the search, then the arrow keys) to see the best mission for it, the other missions by how sure they are, and who owns it.</p>
        </div>
        <dl class="grid grid-cols-3 gap-2 text-left">
          <div class="rounded-lg border px-3 py-2"><dt class="text-muted-foreground text-[11px]">In the list</dt><dd class="m-0 text-[18px] font-bold">{sum.total}</dd></div>
          <div class="rounded-lg border px-3 py-2"><dt class="text-muted-foreground text-[11px]">Owned</dt><dd class="m-0 text-[18px] font-bold">{sum.owned}{#if sum.maybe}<span class="text-muted-foreground ml-1 text-[12px] font-normal">· {sum.maybe} maybe</span>{/if}</dd></div>
          <div class="rounded-lg border px-3 py-2"><dt class="text-muted-foreground text-[11px]">Not owned</dt><dd class="m-0 text-[18px] font-bold">{sum.total - sum.owned}</dd></div>
        </dl>
        <ul class="grid gap-1 text-left text-[12.5px]" aria-label="How the listed blueprints are awarded">
          {#each WHERE_FROM.filter((w) => sum.from[w.id] || w.id !== 'unknown') as w (w.id)}
            <li class="flex items-center gap-2" style="--c: {TONE_VAR[w.tone]}">
              <span class={cn('size-2 rounded-full bg-(--c)', w.tone === 'unknown' && 'border border-dashed border-(--c) bg-transparent')} aria-hidden="true"></span>
              <span class="flex-1">{w.label}</span><span class="text-muted-foreground font-mono">{sum.from[w.id] ?? 0}</span>
            </li>
          {/each}
        </ul>
        <p class="text-muted-foreground text-[11.5px]">{tallyText(sum)}: maybe owned counts as not owned.</p>
      </div>
    {/if}
  </div>
</div>
</div>
