<script lang="ts">
  /**
   * Plan view: a compact list on the left (windowed; arrow keys move the selection; one tab stop,
   * kept on a drawn row) and the detail on the right. "List: Blueprints | Missions" (remembered
   * with the other prefs) picks what the list holds:
   * - Blueprints: "How to get it" for the selected blueprint (the shared detail), then the rest of
   *   its type, still-to-get first.
   * - Missions: the missions that award the listed blueprints, most still to get first, each with
   *   how many it awards you own; the right pane shows the selected mission (its facts, then its
   *   blueprints "Still missing" and "Already owned"). A blueprint there opens the usual detail
   *   with "Back to <mission>".
   * With nothing selected the right side sums up the list and says how to pick, and (Blueprints)
   * sums the raw materials of the listed blueprints you do not own (PlanMaterials); it never
   * previews a row on its own. A control that goes with what it closes hands the focus to the
   * row it belongs to.
   */
  import { tick } from 'svelte';
  import ArrowLeft from '@lucide/svelte/icons/arrow-left';
  import Table from '@lucide/svelte/icons/table';
  import X from '@lucide/svelte/icons/x';
  import { Button } from '@/components/ui/button';
  import Segmented from '@/components/common/Segmented.svelte';
  import VirtualList from '@/components/common/VirtualList.svelte';
  import AwardBadge, { TONE_VAR } from './AwardBadge.svelte';
  import BlueprintDetail from './BlueprintDetail.svelte';
  import BlueprintHead from './BlueprintHead.svelte';
  import OwnThis from './OwnThis.svelte';
  import Hl from './Hl.svelte';
  import OwnMark from './OwnMark.svelte';
  import AddedChip from './AddedChip.svelte';
  import PlanMaterials from './PlanMaterials.svelte';
  import { materialKeys } from '@/lib/bpmaterials';
  import { earnFor, makerLabel, missionTitle, sourceText, type PlanList } from '@/lib/bpfinder';
  import { missionFacts, oddsText, rowMeta } from '@/lib/bpdetail';
  import { missionSummary, missionWhere, type MissionAward, type MissionEntry } from '@/lib/bpmissions';
  import { WHERE_FROM, awardTag, chanceText, listSummary, missionsOf, ownState, ownersOf, relatives, relativesLabel, shownRoute, stepKey, tallyText, type BpView, type FinderCtx } from '@/lib/bpviews';
  import type { BlueprintRow, ChannelRef } from '@/lib/contract/types';
  import { fmtDate } from '@/lib/format';
  import { cn } from '@/lib/utils';

  let {
    target,
    ctx,
    rows,
    inView,
    list,
    onlist,
    missions,
    selMission,
    onmission,
    selected,
    onselect,
    onjump,
    onview,
    listKey,
    class: className = '',
  }: {
    /** The page's channel: the recipes of the Plan materials are read from its game data. */
    target: ChannelRef;
    ctx: FinderCtx;
    rows: BlueprintRow[];
    /** Every blueprint in view (the rest of a type is not narrowed by the search). */
    inView: BlueprintRow[];
    list: PlanList;
    onlist: (l: PlanList) => void;
    /** The Missions list (empty while the list shows blueprints). */
    missions: MissionEntry[];
    selMission: string | null;
    onmission: (id: string | null) => void;
    selected: string | null;
    onselect: (key: string | null) => void;
    onjump: (key: string) => void;
    onview: (v: BpView) => void;
    listKey: string;
    class?: string;
  } = $props();

  const ROW = 58;
  const byMission = $derived(list === 'missions');
  // The Missions list can select a blueprint the blueprint list does not hold (an owned one in Not owned).
  const cur = $derived(selected === null ? null : (ctx.rowOf(selected) ?? null));
  const idx = $derived(selected === null ? -1 : rows.findIndex((r) => r.key === selected));
  const curMission = $derived(selMission === null ? null : (missions.find((m) => m.id === selMission) ?? null));
  const midx = $derived(selMission === null ? -1 : missions.findIndex((m) => m.id === selMission));
  let revealSeq = $state(0);
  let listEl = $state<HTMLElement | null>(null);
  let paneEl = $state<HTMLElement | null>(null);
  // Show the selection in the list when this view opens with one (and after a jump).
  let lastSel: string | null = null;
  $effect(() => {
    const s = byMission ? selMission : selected;
    if (s === lastSel) return;
    lastSel = s;
    if ((byMission ? midx : idx) >= 0) revealSeq++;
  });

  // The rows drawn: the list's one tab stop stays on one of them.
  let drawn = $state({ first: 0, end: 0 });
  const onrange = (first: number, end: number) => {
    if (first !== drawn.first || end !== drawn.end) drawn = { first, end };
  };
  const tabAt = (i: number, sel: number) => (sel >= drawn.first && sel < drawn.end ? i === sel : i === drawn.first);

  async function focusIn(el: HTMLElement | null, sel: string) {
    await tick();
    for (let k = 0; k < 4; k++) {
      const x = el?.querySelector<HTMLElement>(sel);
      if (x) return x.focus();
      await new Promise((r) => requestAnimationFrame(() => r(null)));
    }
  }
  const focusKey = (key: string) => focusIn(listEl, `[data-key="${CSS.escape(key)}"]`);
  const pageOf = () => Math.max(1, Math.floor((listEl?.clientHeight ?? ROW * 10) / ROW) - 1);
  const delta = (e: KeyboardEvent, n: number) => (e.key === 'ArrowDown' ? 1 : e.key === 'ArrowUp' ? -1 : e.key === 'PageDown' ? pageOf() : e.key === 'PageUp' ? -pageOf() : e.key === 'Home' ? -n : e.key === 'End' ? n : 0);
  function onkeydown(e: KeyboardEvent) {
    const d = delta(e, rows.length);
    if (!d) return;
    e.preventDefault();
    const k = stepKey(rows, selected, d);
    if (k === null) return;
    onselect(k);
    void focusKey(k);
  }
  function onmissionkey(e: KeyboardEvent) {
    const d = delta(e, missions.length);
    if (!d) return;
    e.preventDefault();
    const k = stepKey(
      missions.map((m) => ({ key: m.id })),
      selMission,
      d,
    );
    if (k === null) return;
    onmission(k);
    void focusKey(k);
  }
  /** Down from the search, or after another view's link: to the selected row, or the first. */
  export function focusFirst() {
    if (byMission) {
      const k = selMission ?? missions[0]?.id;
      if (!k) return;
      if (!selMission) onmission(k);
      revealSeq++;
      return void focusKey(k);
    }
    const k = selected ?? rows[0]?.key;
    if (!k) return;
    if (!selected) onselect(k);
    revealSeq++;
    void focusKey(k);
  }
  /** One blueprint's list row (after its detail closes); in the Missions list, the mission's. */
  export function focusItem(key: string) {
    if (byMission) return focusFirst();
    void focusKey(key);
  }
  /** One mission's list row. */
  export function focusMission(id: string) {
    void focusKey(id);
  }
  /** Close the blueprint: the focus goes to its row, or (from a mission) to it in the mission. */
  function closeBlueprint(key: string) {
    onselect(null);
    if (byMission && curMission) void focusIn(paneEl, `[data-award="${CSS.escape(key)}"]`);
    else void focusKey(key);
  }
  /** A blueprint of the selected mission: its detail, the focus on "Back to <mission>". */
  function openAward(key: string) {
    onselect(key);
    void focusIn(paneEl, '[data-back]');
  }
  function closeMission(id: string) {
    onmission(null);
    void focusKey(id);
  }

  const REL_MAX = 24;
  let relAll = $state<string | null>(null);
  const rel = $derived(cur ? relatives(inView, cur, ctx, ctx.earnChans) : []);
  const relOwned = $derived(cur ? inView.filter((x) => x.kind === cur.kind && (cur.type_label === null || x.type_label === cur.type_label) && ownState(x, ctx) === 'owned').length : 0);
  const sum = $derived(listSummary(rows, ctx, ctx.earnChans));
  const msum = $derived(missionSummary(missions));
  const matKeys = $derived(materialKeys(rows, (r) => ownState(r, ctx) === 'owned'));
  const LISTS: { id: PlanList; label: string }[] = [
    { id: 'blueprints', label: 'Blueprints' },
    { id: 'missions', label: 'Missions' },
  ];

  /** The second line of a list row: why the search found it, who owns it (Owned), or what it is. */
  function sub(r: BlueprintRow, way: ReturnType<typeof shownRoute>): { via: string | null; text: string } {
    if (way.via && way.route?.mission) return { via: missionTitle(way.route.mission), text: '' };
    if (ctx.mode === 'owned') {
      const o = ownersOf(r, ctx).find((x) => x.picked && !x.maybe);
      if (o) return { via: null, text: [o.name, o.acquired ? `since ${fmtDate(o.acquired)}` : o.sources.map(sourceText).join(', ')].filter(Boolean).join(' · ') };
    }
    return { via: null, text: [r.type_label, r.size !== null ? `S${r.size}` : r.class, r.grade, r.manufacturer ? makerLabel(r) : null].filter(Boolean).join(' · ') || rowMeta(r) };
  }
</script>

{#snippet award(a: MissionAward, m: MissionEntry)}
  {@const tag = awardTag({ earn: a.earn, mission: m.mission, chance: a.chance })}
  {@const odds = chanceText(a.chance)}
  <li>
    <button
      type="button"
      data-award={a.row.key}
      class="hover:border-input focus-visible:ring-ring/60 bg-background/30 grid w-full grid-cols-[1.1rem_minmax(0,1fr)_auto] items-center gap-x-2.5 rounded-lg border px-3 py-2 text-left outline-none focus-visible:ring-2"
      title={oddsText(a.earn, m.mission.contracts)}
      onclick={() => openAward(a.row.key)}
    >
      <OwnMark state={a.state === 'maybe' ? 'none' : a.state} />
      <span class="grid min-w-0">
        <span class="truncate text-[13px] font-semibold"><Hl text={a.row.name} q={ctx.search} /></span>
        <span class="text-muted-foreground truncate text-[11.5px]">{rowMeta(a.row)}</span>
      </span>
      <span class="flex flex-col items-end gap-1">
        <span class="flex items-center gap-1">{#if a.state === 'maybe'}<OwnMark state="maybe" />{/if}<AwardBadge tone={tag.tone} label={tag.label} hint={tag.hint} /></span>
        {#if odds}<span class="text-muted-foreground font-mono text-[10.5px]">{odds} per run</span>{/if}
      </span>
    </button>
  </li>
{/snippet}

{#snippet meter(m: MissionEntry, cls = '')}
  <span class={cn('bg-secondary flex h-[5px] overflow-hidden rounded-full', cls)} aria-hidden="true">
    <span class="bg-primary block h-full" style="width: {(m.owned / Math.max(1, m.total)) * 100}%"></span>
  </span>
{/snippet}

<div class={cn('min-h-0 @container', className)}>
<div class="bg-card grid h-full min-h-0 grid-cols-1 grid-rows-[minmax(12rem,40%)_minmax(0,1fr)] overflow-hidden rounded-lg border @min-[44rem]:grid-cols-[minmax(16rem,22rem)_minmax(0,1fr)] @min-[44rem]:grid-rows-1">
  <div class="flex min-h-0 flex-col border-b @min-[44rem]:border-r @min-[44rem]:border-b-0">
    <div class="flex shrink-0 items-center gap-2 border-b px-3 py-1.5">
      <span class="text-muted-foreground font-mono text-[10.5px] font-semibold tracking-[0.12em] uppercase" aria-hidden="true">List</span>
      <Segmented ariaLabel="List" size="sm" options={LISTS} value={list} onchange={onlist} />
    </div>
    <div bind:this={listEl} class="min-h-0 flex-1">
      {#if byMission}
        {#if missions.length}
          <VirtualList items={missions} rowHeight={ROW} key={(m) => m.id} label="Missions" resetKey={listKey} reveal={midx} revealKey={revealSeq} onkeydown={onmissionkey} {onrange} class="h-full">
            {#snippet row(m, i)}
              {@const on = m.id === selMission}
              {@const where = missionWhere(m.mission)}
              <button
                type="button"
                data-key={m.id}
                aria-current={on ? 'true' : undefined}
                tabindex={tabAt(i, midx) ? 0 : -1}
                class={cn(
                  'focus-visible:ring-ring/60 grid h-full w-full grid-cols-[minmax(0,1fr)_auto] items-center gap-x-2.5 gap-y-0.5 border-b px-3 text-left outline-none focus-visible:ring-2 focus-visible:ring-inset',
                  on ? 'bg-primary/11 shadow-[inset_3px_0_0_var(--primary)]' : 'hover:bg-accent/45',
                )}
                onclick={() => onmission(on ? null : m.id)}
              >
                <span class={cn('min-w-0 truncate text-[13px] font-semibold', !m.mission.title && 'font-mono text-[12px]')} title={missionTitle(m.mission)}><Hl text={missionTitle(m.mission)} q={ctx.search} /></span>
                <span class="text-right font-mono text-[10.5px] whitespace-nowrap">{#if m.missing}<span class="text-warning font-semibold">{m.missing} missing</span>{:else}<span class="text-success">all owned</span>{/if}</span>
                <span class="text-muted-foreground flex min-w-0 items-center gap-1.5 text-[11.5px]"><span class="truncate">{#if where}<Hl text={where} q={ctx.search} />{:else}System not known{/if}</span><AddedChip added={m.mission.added} compact class="h-4 px-1.5 text-[10.5px]" /></span>
                <span class="flex items-center justify-end gap-1.5">
                  {@render meter(m, 'w-8')}
                  <span class="text-muted-foreground font-mono text-[10.5px] whitespace-nowrap">{m.owned} of {m.total} owned</span>
                </span>
              </button>
            {/snippet}
          </VirtualList>
        {:else}
          <p class="text-muted-foreground px-4 py-6 text-center text-[12.5px]">
            {ctx.mode === 'missing' ? 'No mission awards a listed blueprint you still lack.' : 'No mission awards the listed blueprints.'}{ctx.readChannels.length ? '' : " This build's contracts have not been read yet."}
          </p>
        {/if}
      {:else}
        <VirtualList items={rows} rowHeight={ROW} key={(r) => r.key} label="Blueprints" resetKey={listKey} reveal={idx} revealKey={revealSeq} {onkeydown} {onrange} class="h-full">
          {#snippet row(r, i)}
            {@const on = r.key === selected}
            {@const st = ownState(r, ctx)}
            {@const way = shownRoute(ctx.data, r, ctx.search, ctx.earnChans)}
            {@const tag = awardTag(way.route, way.known)}
            {@const n = missionsOf(r, ctx.earnChans)}
            {@const s = sub(r, way)}
            <button
              type="button"
              data-key={r.key}
              aria-current={on ? 'true' : undefined}
              tabindex={tabAt(i, idx) ? 0 : -1}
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
              <span class="text-muted-foreground flex min-w-0 items-center gap-1.5 text-[11.5px]"
                ><span class="truncate">{#if s.via}via <span class="text-foreground/80"><Hl text={s.via} q={ctx.search} /></span>{:else}<Hl text={s.text} q={ctx.search} />{/if}</span><AddedChip added={r.added} compact class="h-4 px-1.5 text-[10.5px]" /></span
              >
            </button>
          {/snippet}
        </VirtualList>
      {/if}
    </div>
  </div>

  <div bind:this={paneEl} class="min-h-0 overflow-y-auto bg-[linear-gradient(180deg,color-mix(in_srgb,var(--primary)_4%,var(--card)),var(--card)_180px)] px-5 pt-4 pb-6">
    {#if cur}
      {@const back = byMission && curMission && curMission.awards.some((a) => a.row.key === cur.key) ? curMission : null}
      <div class="grid gap-4">
        {#if back}
          <button type="button" data-back class="text-primary focus-visible:ring-ring/60 -mb-1 inline-flex w-fit items-center gap-1.5 rounded-sm text-[12.5px] underline-offset-2 outline-none hover:underline focus-visible:ring-2" onclick={() => closeBlueprint(cur.key)}>
            <ArrowLeft class="size-3.5" aria-hidden="true" /><span>Back to <span class={cn(!back.mission.title && 'font-mono')}>{missionTitle(back.mission)}</span></span>
          </button>
        {/if}
        <BlueprintHead {ctx} row={cur} id="bp-plan-title">
          {#snippet actions()}
            <OwnThis {ctx} row={cur} />
            <Button variant="outline" size="sm" onclick={() => onview('table')}><Table aria-hidden="true" /> Show in Table</Button>
            <Button variant="ghost" size="icon-sm" aria-label="Close" title="Close (Esc)" onclick={() => closeBlueprint(cur.key)}><X aria-hidden="true" /></Button>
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
                  <OwnMark state={st} />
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
    {:else if byMission && curMission}
      {@const m = curMission}
      {@const lack = m.awards.filter((a) => a.state !== 'owned')}
      {@const have = m.awards.filter((a) => a.state === 'owned')}
      <div class="grid gap-4">
        <header class="flex items-start gap-3">
          <div class="grid min-w-0 flex-1 gap-1">
            <h2 class={cn('text-[17px] leading-tight font-bold', !m.mission.title && 'font-mono text-[15px]')}><Hl text={missionTitle(m.mission)} q={ctx.search} /></h2>
            <dl class="text-muted-foreground flex flex-wrap gap-x-4 gap-y-0.5 text-[12px]">
              {#each missionFacts(m.mission) as f (f.label)}
                <div class="flex gap-1"><dt>{f.label}</dt><dd class="text-foreground/90 m-0">{#if f.label === 'Faction' || f.label === 'System'}<Hl text={f.value} q={ctx.search} />{:else}{f.value}{/if}</dd></div>
              {/each}
            </dl>
            {#if m.mission.title}<p class="text-muted-foreground/70 truncate font-mono text-[10.5px]" title={m.mission.record}>{m.mission.record}</p>{/if}
          </div>
          <Button variant="ghost" size="icon-sm" aria-label="Close mission" title="Close (Esc)" onclick={() => closeMission(m.id)}><X aria-hidden="true" /></Button>
        </header>
        <div class="grid gap-1.5 rounded-lg border px-3.5 py-2.5">
          <span class="flex items-baseline gap-1.5 text-[13px]">
            <b class="text-[18px] leading-none">{m.owned}</b><span class="text-muted-foreground">of {m.total} blueprint{m.total === 1 ? '' : 's'} it awards owned</span>
            {#if m.missing}<span class="text-warning ml-auto font-mono text-[12px] font-semibold">{m.missing} missing{m.maybe ? ` · ${m.maybe} maybe` : ''}</span>{/if}
          </span>
          {@render meter(m)}
        </div>
        <section class="grid gap-2" aria-labelledby="bp-plan-lack">
          <h3 id="bp-plan-lack" class="text-muted-foreground flex items-center gap-2 font-mono text-[10.5px] font-semibold tracking-[0.12em] uppercase">
            Still missing <span class="font-sans text-[11.5px] font-normal tracking-normal normal-case">{lack.length}</span>
            <span class="bg-border h-px flex-1" aria-hidden="true"></span>
          </h3>
          {#if lack.length}
            <ul class="grid gap-1.5 @min-[64rem]:grid-cols-2">{#each lack as a (a.row.key)}{@render award(a, m)}{/each}</ul>
          {:else}
            <p class="text-muted-foreground text-[12.5px]">Nothing: you own every blueprint it awards{ctx.search.trim() || ctx.mode !== 'all' ? ' that the list holds' : ''}.</p>
          {/if}
        </section>
        {#if have.length}
          <section class="grid gap-2" aria-labelledby="bp-plan-have">
            <h3 id="bp-plan-have" class="text-muted-foreground flex items-center gap-2 font-mono text-[10.5px] font-semibold tracking-[0.12em] uppercase">
              Already owned <span class="font-sans text-[11.5px] font-normal tracking-normal normal-case">{have.length}</span>
              <span class="bg-border h-px flex-1" aria-hidden="true"></span>
            </h3>
            <ul class="grid gap-1.5 @min-[64rem]:grid-cols-2">{#each have as a (a.row.key)}{@render award(a, m)}{/each}</ul>
          </section>
        {/if}
      </div>
    {:else if byMission}
      <div class="mx-auto grid max-w-lg gap-4 pt-10 text-center">
        <div class="grid gap-1">
          <h2 class="text-[15px] font-semibold">Pick a mission</h2>
          <p class="text-muted-foreground text-[12.5px]">The missions that award the listed blueprints, the ones with most still to get first. Choose one (or press Down from the search, then the arrow keys) to see what it awards, what you still lack and how sure each is.</p>
        </div>
        <dl class="grid grid-cols-3 gap-2 text-left">
          <div class="rounded-lg border px-3 py-2"><dt class="text-muted-foreground text-[11px]">Missions</dt><dd class="m-0 text-[18px] font-bold">{msum.missions}</dd></div>
          <div class="rounded-lg border px-3 py-2"><dt class="text-muted-foreground text-[11px]">With something missing</dt><dd class="m-0 text-[18px] font-bold">{msum.withMissing}</dd></div>
          <div class="rounded-lg border px-3 py-2"><dt class="text-muted-foreground text-[11px]">Blueprints to get</dt><dd class="m-0 text-[18px] font-bold">{msum.missing}</dd></div>
        </dl>
        <p class="text-muted-foreground text-[11.5px]">Maybe owned counts as missing.</p>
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
        <PlanMaterials {target} keys={matKeys} />
      </div>
    {/if}
  </div>
</div>
</div>
