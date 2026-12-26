<script lang="ts">
  /**
   * The one detail of a blueprint, the same in every view (Table: the expanded row; Collection:
   * the slide-over; Plan: the right pane). "How to get it": every mission that awards it, surest
   * first, the first one the best bet, each with its faction, system, odds and what else it
   * awards (click to show that one); then who owns it (first in Owned mode). A blueprint the
   * counted characters already own has nothing to win: "Where it comes from" lists the same
   * missions without a best bet or odds, each saying what is still new to you there (whether
   * the game leaves owned blueprints out of a draw is not known, so no new chance is claimed).
   * Not aria-live: a selection change is announced by the page's short status line.
   */
  import ExternalLink from '@lucide/svelte/icons/external-link';
  import ChannelBadge from '@/components/common/ChannelBadge.svelte';
  import LabItemButton from '@/components/common/LabItemButton.svelte';
  import { Button } from '@/components/ui/button';
  import AwardBadge, { TONE_VAR } from './AwardBadge.svelte';
  import Hl from './Hl.svelte';
  import OwnMark from './OwnMark.svelte';
  import OwnThis from './OwnThis.svelte';
  import { AWARD_TEXT, missionFacts, oddsText, routes, siblings, type Route } from '@/lib/bpdetail';
  import { leftText, missionLeft } from '@/lib/bpmissions';
  import { missionTitle, sourceText } from '@/lib/bpfinder';
  import { awardTag, chanceText, ownState, ownersOf, type CharOwner, type FinderCtx } from '@/lib/bpviews';
  import type { BlueprintRow } from '@/lib/contract/types';
  import { fmtDate } from '@/lib/format';
  import { app } from '@/lib/stores/app.svelte';
  import { dev } from '@/lib/stores/dev.svelte';
  import { cn } from '@/lib/utils';

  let { ctx, row: r, wide = false, onjump }: { ctx: FinderCtx; row: BlueprintRow; wide?: boolean; onjump: (key: string) => void } = $props();

  const list = $derived(routes(ctx.data, r, ctx.earnChans));
  const owners = $derived(ownersOf(r, ctx));
  const sure = $derived(owners.filter((o) => !o.maybe));
  const maybes = $derived(owners.filter((o) => o.maybe));
  const own = $derived(ownState(r, ctx));
  /** Marked (or unmarked) here, so it no longer belongs in this list; it stays while it is open. */
  const leaving = $derived(ctx.keep !== r.key ? null : ctx.mode === 'missing' && own === 'owned' ? 'You own it now: it leaves the Not owned list when you close it.' : ctx.mode === 'owned' && own !== 'owned' ? 'Not owned any more: it leaves the Owned list when you close it.' : null);
  /** Owned: nothing to win, so no best bet and no odds. */
  const had = $derived(own === 'owned');
  const whose = $derived(ctx.chars.length ? ctx.chars.map(ctx.charName).join(', ') : 'any of your characters');
  const SIB_MAX = 8;
  let moreSibs = $state<Record<string, boolean>>({});
  // A new blueprint starts with every "Also awards" list short.
  $effect(() => {
    void r.key;
    moreSibs = {};
  });
  const uid = $props.id();
  /** Take the mark back where it was made: the page's channel first (with All channels it can be another). */
  const unmark = (o: CharOwner) => ctx.setOwned?.(r.key, o.id, false, o.markedOn.includes(ctx.channel) ? ctx.channel : o.markedOn[0]!);
  const when = (o: CharOwner) => (o.maybe ? '' : o.acquired ? `since ${fmtDate(o.acquired)}` : o.marked ? `marked on ${fmtDate(o.marked)}` : '');

  const findMission = (generator: string) => dev.findRecord(generator, () => app.go('explorer'));
  const summary = (rs: Route[]) => `${rs.length} mission${rs.length === 1 ? '' : 's'}${rs.length > 1 && !had ? ', surest first' : ''}`;
</script>

{#snippet facts(x: Route)}
  {#if x.mission}
    {@const m = x.mission}
    <dl class="text-muted-foreground flex flex-wrap gap-x-4 gap-y-0.5 text-[12px]">
      {#each missionFacts(m) as f (f.label)}
        <div class="flex gap-1"><dt>{f.label}</dt><dd class="text-foreground/90 m-0">{#if f.label === 'Faction' || f.label === 'System'}<Hl text={f.value} q={ctx.search} />{:else}{f.value}{/if}</dd></div>
      {/each}
    </dl>
  {/if}
{/snippet}

{#snippet also(x: Route)}
  {@const sibs = siblings(ctx.missionsBy, x.earn.mission, r.key, ctx.earnChans, ctx.rowOf)}
  {@const sk = `${x.earn.mission}`}
  {#if sibs.length}
    {@const open = moreSibs[sk] || sibs.length <= SIB_MAX + 1}
    <div class="flex flex-wrap items-center gap-1.5 text-[12px]">
      <span class="text-muted-foreground">Also awards</span>
      {#each open ? sibs : sibs.slice(0, SIB_MAX) as b (b.key)}
        {@const br = ctx.rowOf(b.key)}
        {@const st = br ? ownState(br, ctx) : 'none'}
        <button
          type="button"
          class="border-border bg-secondary/60 hover:border-primary hover:text-primary focus-visible:ring-ring/60 inline-flex h-6 items-center gap-1 rounded-md border px-2 outline-none focus-visible:ring-2"
          title={`${b.name}: ${AWARD_TEXT[b.award].short}${st === 'owned' ? ', owned' : st === 'maybe' ? ', maybe owned' : ''}`}
          onclick={() => onjump(b.key)}
        >
          {#if st === 'owned'}<OwnMark state="owned" class="[&_svg]:size-3" />{:else if st === 'maybe'}<OwnMark state="maybe" class="h-4 px-1 text-[10px]" />{/if}
          <span>{b.name}</span>
        </button>
      {/each}
      {#if !open}
        <button type="button" class="text-primary underline-offset-2 hover:underline" onclick={() => (moreSibs = { ...moreSibs, [sk]: true })}>+{sibs.length - SIB_MAX} more</button>
      {/if}
    </div>
  {/if}
{/snippet}

{#snippet left(x: Route)}
  {#if x.mission}
    {@const l = missionLeft(ctx.data, ctx.missionsBy, x.earn.mission, ctx.earnChans, ctx.rowOf, ctx)}
    {#if had || (x.earn.award !== 'guaranteed' && l.total > 1)}
      <p class={cn('flex flex-wrap items-center gap-1.5 text-[12.5px]', had && !l.missing ? 'text-muted-foreground' : 'text-foreground/90')}>
        <span class={cn(l.missing && 'font-semibold')}>{leftText(l)}</span>
        {#if l.maybe}<span class="text-muted-foreground inline-flex items-center gap-1">· {l.maybe}<OwnMark state="maybe" class="h-4 px-1 text-[10px]" /></span>{/if}
      </p>
    {/if}
  {/if}
{/snippet}

{#snippet extras(x: Route)}
  {#if ctx.scopeAll && x.earn.channels.length < ctx.readChannels.length}{#each x.earn.channels as c (c)}<ChannelBadge channel={c} variant="badge" title={`In ${c}'s build`} />{/each}{/if}
  {#if ctx.devOn && x.mission}
    {@const g = x.mission.generator}
    <button type="button" class="text-primary focus-visible:ring-ring/60 inline-flex items-center gap-1 rounded-sm text-[11.5px] underline-offset-2 outline-none hover:underline focus-visible:ring-2" title="Search the Explorer for {g}" onclick={() => findMission(g)}>Find in Explorer<ExternalLink class="size-3 shrink-0" aria-hidden="true" /></button>
  {/if}
{/snippet}

{#snippet owned()}
  <section class="grid gap-2" aria-labelledby="{uid}-own">
    <h3 id="{uid}-own" tabindex="-1" data-own-heading class="outline-none text-muted-foreground flex items-center gap-2 font-mono text-[10.5px] font-semibold tracking-[0.12em] uppercase">
      Who owns it
      <span class="font-sans text-[11.5px] font-normal tracking-normal normal-case">{sure.length} character{sure.length === 1 ? '' : 's'}{maybes.length ? ` · ${maybes.length} maybe` : ''}</span>
      <span class="bg-border h-px flex-1" aria-hidden="true"></span>
    </h3>
    {#if owners.length}
      <ul class={cn('grid rounded-lg border px-3.5 py-1', own === 'owned' && ctx.mode === 'owned' ? 'border-success/40 bg-success/5' : 'bg-background/30')}>
        {#each owners as o (o.id + (o.maybe ? '?' : ''))}
          <li class={cn('grid grid-cols-[auto_minmax(0,1fr)_auto] items-center gap-x-3 border-t py-1.5 text-[12.5px] first:border-t-0', !o.picked && 'text-muted-foreground')}>
            <span class="flex items-center gap-1.5 font-medium">
              {#if o.maybe}<OwnMark state="maybe" />{/if}{o.name}
              {#if !o.picked}<span class="border-border rounded-[3px] border px-1 font-mono text-[9.5px]" title="Another character is picked under Ownership">not counted</span>{/if}
              {#if ctx.scopeAll}{#each o.channels as c (c)}<ChannelBadge channel={c} />{/each}{/if}
            </span>
            <span class="text-muted-foreground truncate">{o.maybe ? 'an owned name of theirs could be this blueprint or another one' : o.sources.map(sourceText).join(', ')}</span>
            <span class="text-muted-foreground flex items-center gap-2 font-mono text-[11.5px] whitespace-nowrap">
              {when(o)}
              {#if ctx.setOwned && !o.maybe && o.markedOn.length}
                <Button variant="ghost" size="xs" class="font-sans" data-own-remove={o.id} aria-label="Remove: {o.name} no longer owns {r.name} by hand" title={o.sources.length > 1 ? 'Takes back “Added by hand”; it stays owned by the other source' : 'Takes back “Added by hand”'} onclick={() => unmark(o)}>Remove</Button>
              {/if}
            </span>
          </li>
        {/each}
      </ul>
    {:else}
      <p class="text-muted-foreground text-[12.5px]">{ctx.chars.length ? `Not owned by ${whose}` : 'None of your characters owns it'}{ctx.scopeAll ? '' : ` on ${ctx.channel}`}.</p>
    {/if}
    {#if had}<OwnThis {ctx} row={r} quiet />{/if}
    {#if leaving}<p class="text-muted-foreground text-[12px]">{leaving}</p>{/if}
  </section>
{/snippet}

<div class="grid gap-4">
  {#if r.record === null && r.candidates.length}
    <section class="grid gap-1 text-[12px]" aria-labelledby="{uid}-could">
      <h3 id="{uid}-could" class="text-muted-foreground font-mono text-[10.5px] font-semibold tracking-[0.12em] uppercase">Could be</h3>
      <ul class="grid gap-0.5">
        {#each r.candidates as k (k)}
          {@const c = ctx.rowOf(k)}
          <li>
            {#if c}<button type="button" class="text-primary focus-visible:ring-ring/60 rounded-sm text-left underline-offset-2 outline-none hover:underline focus-visible:ring-2" onclick={() => onjump(k)}>{[c.name, c.type_label, c.class ?? (c.size !== null ? `S${c.size}` : null), c.record].filter(Boolean).join(' · ')}</button>{:else}{k}{/if}
          </li>
        {/each}
      </ul>
    </section>
  {/if}

  {#if r.record}<LabItemButton record={r.record} class="justify-self-start" />{/if}

  {#if ctx.mode === 'owned'}{@render owned()}{/if}

  <section class="grid gap-2" aria-labelledby="{uid}-how">
    <h3 id="{uid}-how" class="text-muted-foreground flex items-center gap-2 font-mono text-[10.5px] font-semibold tracking-[0.12em] uppercase">
      {had ? 'Where it comes from' : 'How to get it'}
      {#if list && list.length}<span class="font-sans text-[11.5px] font-normal tracking-normal normal-case">{summary(list)}</span>{/if}
      <span class="bg-border h-px flex-1" aria-hidden="true"></span>
    </h3>
    {#if list === null}
      <p class="text-muted-foreground rounded-lg border border-dashed px-4 py-3 text-[12.5px]">{r.record === null ? 'Not known: this name is not one blueprint of the build.' : "Not known yet: this build's contracts have not been read (only a local read of the game data has them). Apply, or Preview changes, reads them."}</p>
    {:else if !list.length}
      <p class="text-muted-foreground rounded-lg border border-dashed px-4 py-3 text-[12.5px]"><span class="text-foreground mb-0.5 block font-semibold">No mission awards this blueprint{ctx.scopeAll ? '' : ` on ${ctx.channel}`}</span>It comes from somewhere else: a shop, a starter set or an event, for example.</p>
    {:else}
      <ol class={cn('grid items-start gap-2', wide && '2xl:grid-cols-2')}>
        {#each list as x, i (`${x.earn.mission}/${x.earn.award}/${i}`)}
          {@const tag = awardTag(x)}
          {@const odds = had ? null : chanceText(x.chance)}
          {@const best = i === 0 && !had}
          {@const title = x.mission ? missionTitle(x.mission) : 'A mission this list does not have (reload the page)'}
          <li
            class={cn('relative grid gap-1.5 rounded-[10px] border py-3 pr-4 pl-14', best ? 'border-[color-mix(in_srgb,var(--c)_50%,transparent)] bg-[color-mix(in_srgb,var(--c)_7%,var(--card))]' : 'bg-background/30', best && wide && '2xl:col-span-2')}
            style="--c: {TONE_VAR[tag.tone]}"
          >
            <span
              class={cn('absolute top-3 left-3.5 grid place-items-center rounded-full font-mono font-bold', best ? 'text-primary-foreground size-8 bg-(--c) text-[14px]' : 'size-7 border-[1.5px] border-(--c) text-(--c) text-[12px]')}
              aria-hidden="true">{i + 1}</span
            >
            {#if best}
              <div class="flex flex-wrap items-center gap-2 font-mono text-[10.5px] font-semibold tracking-[0.12em] text-(--c) uppercase">Best bet <AwardBadge tone={tag.tone} label={tag.label} hint={tag.hint} class="font-sans tracking-normal normal-case" />{@render extras(x)}</div>
              <h4 class={cn('text-[15.5px] leading-snug font-bold', !x.mission?.title && 'font-mono text-[13px]')} title={x.mission?.record}><Hl text={title} q={ctx.search} /></h4>
            {:else}
              <div class="flex flex-wrap items-start justify-between gap-x-3 gap-y-1">
                <h4 class={cn('text-[13.5px] font-semibold', !x.mission?.title && 'font-mono text-[12.5px]')} title={x.mission?.record}><Hl text={title} q={ctx.search} /></h4>
                <span class="flex flex-wrap items-center gap-2">{@render extras(x)}<AwardBadge tone={tag.tone} label={tag.label} hint={tag.hint} />{#if odds}<span class="text-muted-foreground font-mono text-[11px]">{odds} per run</span>{/if}</span>
              </div>
            {/if}
            {@render left(x)}
            {@render facts(x)}
            {#if best && odds}
              <div class="flex flex-wrap items-center gap-x-2.5 gap-y-1">
                <span class="min-w-10 font-mono text-[12px] font-semibold text-(--c)">{odds}</span>
                <span class="bg-secondary h-1.5 max-w-56 min-w-24 flex-1 overflow-hidden rounded-full" aria-hidden="true"><span class="block h-full rounded-full bg-(--c)" style="width: {Math.max(3, (x.chance ?? 0) * 100)}%"></span></span>
                <span class="text-muted-foreground text-[12px]">per completion</span>
              </div>
            {/if}
            <p class="text-muted-foreground text-[11.5px]">{x.mission ? oddsText(x.earn, x.mission.contracts) : ''}</p>
            {@render also(x)}
          </li>
        {/each}
      </ol>
      {#if !had && list[0]!.earn.award === 'chance'}
        {@const p = list[0]!.chance}
        <p class="text-muted-foreground text-[12px]">No guaranteed mission.{p ? ` At ${chanceText(p)} per completion, expect about ${Math.max(1, Math.round(1 / p))} runs of the best bet.` : ''}</p>
      {/if}
    {/if}
  </section>

  {#if ctx.mode !== 'owned'}{@render owned()}{/if}
</div>
