<script lang="ts">
  /**
   * One mineral in full (`mining_detail`): what it refines into, its quality curve and the
   * place overrides, the rock physics, and every body or belt that spawns it with that
   * place's quality first, then a short rock line and the difficulty estimate. A number the
   * data does not hold says "not known". No ship or laser pick: the head records hold only beam
   * power and range, not the modifiers that decide a head, so a pick would mislead. Places sort
   * most common or best quality first.
   */
  import ChevronRight from '@lucide/svelte/icons/chevron-right';
  import ExternalLink from '@lucide/svelte/icons/external-link';
  import { Button } from '@/components/ui/button';
  import { labHas } from '@/lib/lab';
  import { openLab } from '@/lib/links';
  import Segmented from '@/components/common/Segmented.svelte';
  import type { MineralDetail, MiningPlace } from '@/lib/contract/types';
  import { pctText, qualityText, slotsText, spotPlace } from '@/lib/sources';
  import { numText } from '@/lib/commodities';
  import { airText, airTitle, bodyFacts, gravityText, gravityTitle, curveSource, difficultyInputs, GRADE_LABEL, gradeTone, kindLabel, patchChance, patchText, perPatchText, placeKey, placeName, placeWeights, rangeText, timesText, scaleNote, shareText, sortPlaces, type PlaceSort, bestPicks, flyingWords, rankPlaces, FIRST_DIR, sortByColumn, type PlaceColumn, type SortDir, quantumText, quantumTitle, groundText, groundList } from '@/lib/mining';
  import { app } from '@/lib/stores/app.svelte';
  import Crosshair from '@lucide/svelte/icons/crosshair';
  import { targetFor } from '@/lib/miningTargets';
  import { miningTargets } from '@/lib/stores/miningTargets.svelte';
  import { cn } from '@/lib/utils';

  interface Props {
    m: MineralDetail;
    physics: boolean;
    /** `game-mining-spawns` and `game-item-sources` were read. */
    spawnsRead: boolean;
    spotsRead: boolean;
    /** Show a resource on the Commodities tab. */
    oncommodity: (id: string) => void;
  }
  let { m, physics, spawnsRead, spotsRead, oncommodity }: Props = $props();
  /** This mineral as one of the channel's ore targets (lib/stores/miningTargets.svelte.ts). */
  const scope = $derived(app.targetKey);
  const target = $derived(targetFor(miningTargets.of(scope), m.name, m.refined?.name));

  let sort = $state<PlaceSort>('recommended');
  let open = $state<Record<string, boolean>>({});
  const SORTS: { id: PlaceSort; label: string; hint: string }[] = [
    { id: 'recommended', label: 'Recommended', hint: 'Most good rocks for the time spent searching first: how often its patches show up, rocks per patch and the share at 700 or more, with a little off for thick air and high gravity. An estimate' },
    { id: 'common', label: 'Most common', hint: 'By mining kind, then spawn weight' },
    { id: 'quality', label: 'Best quality', hint: 'Highest estimated chance of a roll at 700 or more first; rows with a quality scale below 1 or an unknown curve after the others' },
  ];
  // A click on a column header sorts by it (again: the other way, a third time: off). The
  // preset stays the order of places the column ties.
  let col = $state<PlaceColumn | null>(null);
  let dir = $state<SortDir>('asc');
  const preset = $derived(sortPlaces(m.places, sort));
  const places = $derived(col ? sortByColumn(preset, col, dir, m.places) : preset);
  const sortBy = (c: PlaceColumn) => {
    if (col !== c) [col, dir] = [c, FIRST_DIR[c]];
    else if (dir === FIRST_DIR[c]) dir = dir === 'asc' ? 'desc' : 'asc';
    else col = null;
  };
  const weights = $derived(placeWeights(m.places));
  const ranks = $derived(rankPlaces(m.places));
  const picks = $derived(bestPicks(m.places));
  const key = placeKey;
  /** Raw ids show only with Developer mode on. */
  // Settings > Look > "Show internal names" (ids, class names, paths, raw codes).
  const internal = $derived(app.internalNames);
  // The place column keeps a readable minimum; below that the table scrolls inside its card.
  const PLACE_GRID = 'grid grid-cols-[1rem_1.5rem_minmax(7rem,1.4fr)_3.5rem_3rem_3.5rem_3rem_4.5rem_5.5rem_4rem_minmax(0,1.3fr)_4rem_5rem_minmax(0,1.3fr)_4.5rem] gap-x-2';
  const SPOT_GRID = 'grid grid-cols-[minmax(0,1.3fr)_minmax(0,1.2fr)_4.5rem_4.5rem] gap-x-2';
</script>

{#snippet head(c: PlaceColumn, label: string, title?: string)}
  <button
    type="button"
    class="hover:text-foreground focus-visible:ring-ring/60 -mx-0.5 rounded-sm px-0.5 outline-none focus-visible:ring-2 {col === c ? 'text-foreground' : ''}"
    title={title ? `${title}. Click to sort` : 'Click to sort'}
    onclick={() => sortBy(c)}>{label}{col === c ? (dir === 'asc' ? ' ↑' : ' ↓') : ''}</button
  >
{/snippet}

{#snippet disclosure(label: string)}
  <summary class="eyebrow text-muted-foreground hover:text-foreground focus-visible:ring-ring/60 flex w-fit cursor-pointer list-none items-center gap-1 rounded-sm outline-none focus-visible:ring-2 [&::-webkit-details-marker]:hidden">
    <ChevronRight class="size-3.5 shrink-0 transition-transform group-open:rotate-90 motion-reduce:transition-none" aria-hidden="true" />{label}
  </summary>
{/snippet}

{#snippet quiet(text: string)}
  <p class="text-muted-foreground m-0 text-[12px]">{text}</p>
{/snippet}

{#snippet ref(id: string, name: string)}
  <button
    type="button"
    class="text-primary focus-visible:ring-ring/60 rounded-sm underline-offset-2 outline-none hover:underline focus-visible:ring-2"
    title="Show {name} on the Commodities tab"
    onclick={() => oncommodity(id)}>{name}</button
  >
{/snippet}

<article class="grid gap-4" aria-labelledby="mineral-title">
  <header class="grid gap-1">
    <div class="flex flex-wrap items-center gap-2">
      <h2 id="mineral-title" class="min-w-0 flex-1 text-[16px] font-semibold">{m.name}</h2>
      {#if scope}
        <Button size="sm" variant={target ? 'secondary' : 'outline'} aria-pressed={!!target} onclick={() => (target ? miningTargets.remove(scope, target.key) : miningTargets.add(scope, [{ name: m.name, scu: null, min_quality: null, from: 'hand' }]))}>
          <Crosshair aria-hidden="true" />{target ? 'Target' : 'Add to targets'}
        </Button>
      {/if}
    </div>
    <p class="text-muted-foreground text-[12px]">
      {m.kinds.map(kindLabel).join(', ') || 'No place in the mining data'}{m.tier ? ` · ${m.tier}` : ''}{#if internal}{' · '}<span class="mono select-all">{m.ores.join(', ') || m.id}</span>{/if}
    </p>
    {#if m.commodity}
      <p class="m-0 text-[12.5px]">Prices, cargo and volatility: {@render ref(m.commodity.id, `${m.commodity.name} on Commodities`)}</p>
    {/if}
    {#if m.ores[0] && labHas(app.target?.channel)}
      {@const channel = app.target.channel}
      {@const ore = m.ores[0]}
      <Button variant="outline" size="sm" class="justify-self-start" title="StarOrg Lab, in your browser" onclick={() => void openLab(channel, { kind: 'ore', ore })}><ExternalLink aria-hidden="true" /> Open in Lab map</Button>
    {/if}
  </header>

  <section class="grid gap-1" aria-labelledby="m-refined">
    <h3 id="m-refined" class="eyebrow text-muted-foreground">Raw to refined</h3>
    {#if m.refined}
      <p class="m-0 text-[12.5px]">Refines into {@render ref(m.refined.id, m.refined.name)}.</p>
      {@render quiet('Refining yield: not known. The game files hold no yields, costs or times.')}
    {:else}
      {@render quiet('Not known: the game data names no refined form (sold as it is).')}
    {/if}
  </section>

  <section class="grid gap-1" aria-labelledby="m-quality">
    <h3 id="m-quality" class="eyebrow text-muted-foreground">Quality</h3>
    {#if m.base}
      <p class="m-0 text-[12.5px]">
        Base curve: rolls {qualityText(m.base)}{m.base_high !== null ? ` · ${pctText(m.base_high)} of rolls at 700 or more (est.)` : ''}
      </p>
      {#if m.steps.length}
        <p class="text-muted-foreground m-0 text-[12px]">Shows as {m.steps.map((s) => `${s.shown}${s.share !== null ? ` (${pctText(s.share)})` : ''}`).join(' · ')}</p>
      {/if}
      {#each m.overrides as o, i (i)}
        <p class="m-0 text-[12.5px]">
          <span class="font-medium">{o.location}</span> override: rolls {qualityText(o.range)}
          <span class="text-muted-foreground"
            >· {o.places ? `applies to ${o.places} place${o.places === 1 ? '' : 's'} below` : 'no body or belt of the mining data is that place, so it is not applied to any row'}</span
          >
        </p>
      {/each}
      {#if !m.overrides.length}{@render quiet('No place override: every place rolls the base curve.')}{/if}
    {:else}
      {@render quiet('Not known: no quality curve in the game data.')}
    {/if}
  </section>

  <details class="group grid gap-1">
    {@render disclosure('Rock physics')}
    {#if m.elements.length}
      {#each m.elements as e (e.ore)}
        <p class="m-0 text-[12.5px]">
          {#if m.elements.length > 1}<span class="mono text-muted-foreground text-[11px]">{e.ore}</span>{' · '}{/if}
          resistance {numText(e.resistance, 3)} · instability {numText(e.instability, 2)} · optimal window at {e.window_midpoint !== null ? pctText(e.window_midpoint) : '–'}{e.window_randomness
            ? ` (± ${pctText(e.window_randomness)})`
            : ''}, thinness {numText(e.window_thinness, 3)}
          {#if e.explosion_multiplier !== null}· explosion ×{numText(e.explosion_multiplier, 2)}{/if}
        </p>
      {/each}
      {@render quiet("From the game's rock data. Rock mass: not known (the game rolls it when a rock spawns).")}
    {:else if !physics}
      {@render quiet('Not known yet: the mining physics of this build are not read. Read game data (above) adds them.')}
    {:else}
      {@render quiet('Not known: the game data has no rock physics for this ore.')}
    {/if}
  </details>

  <section class="grid gap-2" aria-labelledby="m-places">
    <div class="flex flex-wrap items-center gap-2">
      <h3 id="m-places" class="eyebrow text-muted-foreground">Where found</h3>
      {#if m.places.length > 1}
        <Segmented size="sm" ariaLabel="Sort places" class="ml-auto" options={SORTS} bind:value={sort} />
      {/if}
    </div>
    {#if !spawnsRead}
      {@render quiet('Not read yet: the mining spawns of this build are not read. Read game data adds them.')}
    {:else if !m.places.length}
      {@render quiet(m.spots.length ? 'No body or belt spawns it: only the spots below place it.' : spotsRead ? 'Not known: no body, belt or spot in the mining data places it.' : 'No body or belt spawns it; the hand-placed spots are not read yet.')}
    {:else}
      {#each picks as pick (pick.kind)}
        <p class="m-0 text-[12.5px]">
          <span class="text-primary font-medium">Best pick{picks.length > 1 ? ` (${kindLabel(pick.kind)})` : ''}:</span>
          {pick.places.slice(0, 3).map((x) => placeName(x)).join(', ')}{pick.places.length > 3 ? ` +${pick.places.length - 3}` : ''}
          <span class="text-muted-foreground">· most good rocks for your search time{pick.flying.length ? `, ${pick.flying.join(', ')}` : ''} (est.)</span>
        </p>
      {/each}
      <div class="-mx-1 overflow-x-auto px-1 pb-1">
      <div role="table" aria-label="Places that spawn {m.name}" class="min-w-[57rem] text-[12.5px]">
        <div role="row" class={cn(PLACE_GRID, 'text-muted-foreground border-b py-1 text-[11px]')}>
          <span role="columnheader"><span class="sr-only">Details</span></span>
          <span role="columnheader" class="text-right" aria-sort={col === 'rank' ? (dir === 'asc' ? 'ascending' : 'descending') : 'none'}>{@render head('rank', '#', 'Rank among places mined the same way: 1 gives the most good rocks for the time spent searching. An estimate')}</span>
          <span role="columnheader" aria-sort={col === 'name' ? (dir === 'asc' ? 'ascending' : 'descending') : 'none'}>{@render head('name', 'Body or belt')}</span>
          <span role="columnheader" class="text-right" aria-sort={col === 'air' ? (dir === 'asc' ? 'ascending' : 'descending') : 'none'}>{@render head('air', 'Air', 'Surface air pressure of the body in atmospheres, read from the game files: thinner air means less drag, so ships fly faster near the ground (the files give no speed figures)')}</span>
          <span role="columnheader" class="text-right" aria-sort={col === 'gravity' ? (dir === 'asc' ? 'ascending' : 'descending') : 'none'}>{@render head('gravity', 'Gravity', 'Surface gravity of the body in g, read from the game files: lower gravity makes hovering and climbing easier (the files give no speed figures)')}</span>
          <span role="columnheader" class="text-right" aria-sort={col === 'quantum' ? (dir === 'asc' ? 'ascending' : 'descending') : 'none'}>{@render head('quantum', 'To quantum', "How far you climb above the ground before quantum travel works: the game's minimum height, or where the air gets thin enough when that is higher. An estimate")}</span>
          <span role="columnheader" aria-sort={col === 'kind' ? (dir === 'asc' ? 'ascending' : 'descending') : 'none'}>{@render head('kind', 'Kind')}</span>
          <span role="columnheader" class="text-right" aria-sort={col === 'patches' ? (dir === 'asc' ? 'ascending' : 'descending') : 'none'}>{@render head('patches', 'Of patches', 'Rocks spawn in patches of one kind of rock. Of the patches of this mining kind at the place, the share that are this rock')}</span>
          <span role="columnheader" aria-sort={col === 'many' ? (dir === 'asc' ? 'ascending' : 'descending') : 'none'}>{@render head('many', 'How many', 'How many of this rock the place spawns, against the place that spawns the most. 0.5× is half as many as there')}</span>
          <span role="columnheader" class="text-right" aria-sort={col === 'patch' ? (dir === 'asc' ? 'ascending' : 'descending') : 'none'}>{@render head('patch', 'Patch size', 'Rocks in one patch, fewest to most. A patch is all one kind of rock')}</span>
          <span role="columnheader" aria-sort={col === 'quality' ? (dir === 'asc' ? 'ascending' : 'descending') : 'none'}>{@render head('quality', 'Quality', "The place's quality curve: an override for the place, else the base curve")}</span>
          <span role="columnheader" class="text-right" aria-sort={col === 'high' ? (dir === 'asc' ? 'ascending' : 'descending') : 'none'}>{@render head('high', '≥ 700 (est.)', "Estimated share of rolls at 700 or more on this place's curve (a normal curve cut to its range; quality scales not applied)")}</span>
          <span role="columnheader" class="text-right" aria-sort={col === 'perPatch' ? (dir === 'asc' ? 'ascending' : 'descending') : 'none'}>{@render head('perPatch', '≥ 700 a patch', 'Rocks at 700 or more you can expect in one patch: the share at 700 or more times the average patch size. Each rock rolls its own quality')}</span>
          <span role="columnheader" aria-sort={col === 'best' ? (dir === 'asc' ? 'ascending' : 'descending') : 'none'}>{@render head('best', 'Best rolls (est.)', "The highest shown quality values on this place's curve and their estimated shares")}</span>
          <span role="columnheader" aria-sort={col === 'difficulty' ? (dir === 'asc' ? 'ascending' : 'descending') : 'none'}>{@render head('difficulty', 'Difficulty', 'An estimate from resistance, instability and the charge window')}</span>
        </div>
        {#each places as p (key(p))}
          {@const k = key(p)}
          {@const on = !!open[k]}
          {@const w = weights.get(k) ?? null}
          {@const r = ranks.get(k) ?? null}
          <div role="row" class={cn(PLACE_GRID, 'items-center py-0.5')}>
            <span role="cell">
              <button
                type="button"
                class="text-muted-foreground hover:text-foreground focus-visible:ring-ring/60 grid size-4 place-items-center rounded-sm outline-none focus-visible:ring-2"
                aria-expanded={on}
                aria-label="{on ? 'Hide' : 'Show'} the rock at {placeName(p)}"
                onclick={() => (open = { ...open, [k]: !on })}><ChevronRight class={cn('size-3.5 transition-transform motion-reduce:transition-none', on && 'rotate-90')} aria-hidden="true" /></button
              >
            </span>
            <span role="cell" class={cn('text-right tabular-nums', r?.rank === 1 ? 'text-primary font-medium' : 'text-muted-foreground')} title={r?.rank ? `Rank ${r.rank} of the ${kindLabel(p.kind)}-mined places` : `Not ranked: ${r?.missing ?? 'not known'}`}>{r?.rank ?? '–'}</span>
            <span role="cell" class="min-w-0 truncate" title={groundText(p) ? `${p.location}: this rock is on ${groundList(p)}` : p.location}>{placeName(p)}{#if groundText(p)}<span class="text-muted-foreground"> · mostly on {groundText(p)} (est.)</span>{/if}</span>
            <span role="cell" class={cn('text-right tabular-nums', p.body_info?.pressure == null && 'text-muted-foreground')} title={airTitle(p.body_info)}>{airText(p.body_info)}</span>
            <span role="cell" class={cn('text-right tabular-nums', p.body_info?.gravity == null && 'text-muted-foreground')} title={gravityTitle(p.body_info)}>{gravityText(p.body_info)}</span>
            <span role="cell" class={cn('text-right tabular-nums', p.body_info?.quantum_altitude == null && 'text-muted-foreground')} title={quantumTitle(p.body_info)}>{quantumText(p.body_info)}</span>
            <span role="cell" class="text-muted-foreground">{kindLabel(p.kind)}</span>
            <span role="cell" class="text-right tabular-nums" title={p.patch_share === null ? 'Not known: the spawn list of this place is not in the data' : `About ${pctText(p.patch_share)} of the ${kindLabel(p.kind)}-mined patches here are this rock`}>{pctText(p.patch_share)}</span>
            <span role="cell" class="flex items-center gap-1.5" title={w === null ? 'Not known: no spawn weight in the data' : w >= 0.995 ? `No place spawns more ${m.name} rocks of this kind` : `${timesText(w)} as many ${m.name} rocks as the place that spawns the most`}>
              {#if w === null}
                <span class="text-muted-foreground">–</span>
              {:else}
                <span class="bg-muted h-1.5 flex-1 overflow-hidden rounded-full" aria-hidden="true">
                  <span class="bg-primary/70 block h-full rounded-full" style:width="{Math.round(w * 100)}%"></span>
                </span>
                <span class="text-muted-foreground w-9 text-right text-[11px] tabular-nums">{timesText(w)}</span>
              {/if}
            </span>
            <span role="cell" class="text-right tabular-nums" title={p.patch ? `${patchText(p.patch)} rocks in a patch, about ${numText(p.patch.mean_size, 0)} on average` : 'Not known: this game data has no patch sizes yet'}>{patchText(p.patch)}</span>
            <span role="cell" class="min-w-0 truncate" title={qualityText(p.quality.range)}>
              {rangeText(p.quality.range)}
              <span class={cn('text-[11px]', p.quality.source === 'override' ? 'text-primary' : p.quality.source === 'unknown' ? 'text-warning' : 'text-muted-foreground')}>· {p.quality.source === 'unknown' ? 'curve not known' : curveSource(p.quality)}</span>
            </span>
            <span role="cell" class={cn('text-right tabular-nums', !p.quality.full_scale && 'text-muted-foreground')} title={scaleNote(p) ?? undefined}>{pctText(p.quality.high)}{p.quality.full_scale ? '' : '*'}</span>
            <span role="cell" class={cn('text-right tabular-nums', !p.quality.full_scale && 'text-muted-foreground')} title={p.patch && p.quality.high !== null ? `${pctText(p.quality.high)} of about ${numText(p.patch.mean_size, 0)} rocks` : undefined}>{perPatchText(p.quality.high, p.patch)}</span>
            <span role="cell" class="text-muted-foreground min-w-0 truncate tabular-nums">{p.quality.top.length ? p.quality.top.map((s) => `${s.shown}${s.share !== null ? ` ${pctText(s.share)}` : ''}`).join(' · ') : '–'}</span>
            <span role="cell" class={cn(gradeTone(p.difficulty?.grade))} title={p.difficulty ? difficultyInputs(p.difficulty) : undefined}>{p.difficulty ? GRADE_LABEL[p.difficulty.grade] : 'Not known'}</span>
          </div>
          {#if on}
            <div role="row" class="bg-muted/40 mb-1 rounded-md px-3 py-2 text-[12px]">
              <div role="cell" class="grid gap-1">
              <p class="m-0">
                <span class="font-medium">Quality here:</span> rolls {qualityText(p.quality.range)} ({p.quality.source === 'unknown' ? 'curve not known, base shares shown' : curveSource(p.quality)}){p.quality.high !== null ? ` · ${pctText(p.quality.high)} of rolls at 700 or more (est.)` : ''}
              </p>
              {#if p.quality.top.length}
                <p class="m-0">
                  Best rolls: {p.quality.top.map((s) => `${s.shown} → ${s.share !== null ? pctText(s.share) : 'not known'}`).join(' · ')}{p.quality.top_share !== null ? ` (together ${pctText(p.quality.top_share)}, est.)` : ''}
                </p>
              {/if}
              {#if scaleNote(p)}<p class="text-warning m-0">* Quality scale ×{p.quality_scales.join(', ×')} in this rock: the data does not say how the game applies it, so the real share may be lower.</p>{/if}
              {#if p.patch}
                <p class="m-0">
                  <span class="font-medium">In one patch (est.):</span> {patchText(p.patch)} rocks, about {numText(p.patch.mean_size, 0)} on average{p.quality.high !== null ? ` · ${perPatchText(p.quality.high, p.patch)} of them at 700 or more` : ''}{#each p.quality.top as s (s.shown)}{@const c = patchChance(s.share, p.patch)}{c !== null ? ` · a ${s.shown} in ${pctText(c)} of patches` : ''}{/each}{p.rock_share !== null ? ` · ${pctText(p.rock_share)} of all ${kindLabel(p.kind)}-mined rocks here` : ''}
                </p>
              {/if}
              <p class="m-0">
                <span class="font-medium">Recommendation (est.):</span>
                {#if r?.rank}rank {r.rank} of the {kindLabel(p.kind)}-mined places{flyingWords(p.body_info).length ? ` · ${flyingWords(p.body_info).join(', ')}` : ''}{:else}not ranked: {r?.missing ?? 'not known'}{/if}
              </p>
              <p class="text-muted-foreground m-0">
                Rock: {p.tier ?? 'tier not known'} · {kindLabel(p.kind)}-mined{p.patch_share !== null ? ` · ${pctText(p.patch_share)} of the ${kindLabel(p.kind)}-mined patches here` : ''}{w !== null ? (w >= 0.995 ? ' · no place spawns more of it' : ` · ${timesText(w)} as many as the top place`) : ''} · {m.name} {shareText(p.min_percent, p.max_percent)}{p.companions.length ? ` · also ${p.companions.join(', ')}` : ''}{p.signature !== null ? ` · signature ${numText(p.signature, 0)}` : ''}
              </p>
              {#if groundText(p)}
                <p class="m-0">
                  <span class="font-medium">Ground:</span> mostly on {groundText(p)} (est.: the ground with the highest density; no file says density means where it spawns most). {groundList(p)}.
                  <span class="text-muted-foreground">From the planet's own file (game version 5.0 and later): it gives a density per ground and no spawn weight, so this place is not ranked or compared with the others. The unit of the density is not stated.</span>
                </p>
              {/if}
              {#if bodyFacts(p.body_info).length}
                <p class="m-0"><span class="font-medium">{p.body ?? placeName(p)}:</span> {bodyFacts(p.body_info).join(' · ')}</p>
              {/if}
              <p class="text-muted-foreground m-0">
                Difficulty (estimate): {#if p.difficulty}{GRADE_LABEL[p.difficulty.grade]} · {difficultyInputs(p.difficulty)}{:else}not known: {physics ? 'no physics record for this ore' : 'the mining physics are not read'}.{/if}
              </p>
              </div>
            </div>
          {/if}
        {/each}
      </div>
      </div>
      <details class="group text-muted-foreground grid gap-1 text-[12px]">
        {@render disclosure('How to read this table')}
        <p class="m-0"><span class="text-foreground font-medium">Of patches:</span> rocks spawn in patches, each patch one kind of rock. Of the patches of that mining kind (hand, ROC or ship) at the place, this is the share that are {m.name}. At 6 %, about 6 of every 100 patches are.</p>
        <p class="m-0"><span class="text-foreground font-medium">Patch size and ≥ 700 a patch:</span> how many rocks one patch holds, and how many of them you can expect at quality 700 or more. Most rocks in a patch roll low; each rock rolls its own quality. Estimates.</p>
        <p class="m-0"><span class="text-foreground font-medium"># and Best pick:</span> an estimate of where you get the most good rocks for the time spent searching. It counts how often the patches show up, how many rocks a patch holds and how many of them are 700 or more, and takes a little off for thick air, high gravity and a long climb to quantum. Places are ranked only against others mined the same way. It does not know how far away a place is.</p>
        <p class="m-0"><span class="text-foreground font-medium">Air and gravity:</span> surface air pressure and gravity of the body, read from the game files. Thinner air means less drag, so ships fly faster near the ground; lower gravity makes hovering and climbing easier. The files give no speed figures.</p>
        <p class="m-0"><span class="text-foreground font-medium">To quantum:</span> how far you climb above the ground before quantum travel works. Every body asks for 2 km; with thick, deep air you climb until the air is thin enough. The air part is an estimate.</p>
        <p class="m-0"><span class="text-foreground font-medium">How many:</span> some places spawn more patches than others. “most” is the place with the most {m.name} patches; “0.5×” has half as many, so you search about twice as long there. The game files give no count per place, only this comparison.</p>
      </details>
    {/if}
  </section>

  {#if !spotsRead && spawnsRead}
    {@render quiet('Hand-placed spots: not read yet. Read game data adds them.')}
  {/if}
  {#if m.spots.length}
    <section class="grid gap-1" aria-labelledby="m-spots">
      <h3 id="m-spots" class="eyebrow text-muted-foreground">Hand-placed spots</h3>
      <div role="table" aria-label="Spots that place {m.name}" class="text-[12.5px]">
        <div role="row" class={cn(SPOT_GRID, 'text-muted-foreground border-b py-1 text-[11px]')}>
          <span role="columnheader">Spot</span>
          <span role="columnheader">Spawn point</span>
          <span role="columnheader" class="text-right" title="How many of the spawn point's slots place this rock, of all its slots. Each time the point spawns, it picks one slot">Slots</span>
          <span role="columnheader" class="text-right" title="Chance that the spawn point picks this rock: its slots' weight against all slots' weight">Slot share</span>
        </div>
        {#each m.spots as s, i (i)}
          <div role="row" class={cn(SPOT_GRID, 'items-baseline py-0.5')}>
            <span role="cell" class="min-w-0 truncate" title={s.area}>{spotPlace(s)}{#if s.place}<span class="text-muted-foreground"> · {s.area}</span>{/if}</span>
            <span role="cell" class="text-muted-foreground min-w-0 truncate" title={s.configs.join(', ')}>{s.configs.join(', ')}</span>
            <span role="cell" class="text-right tabular-nums">{slotsText(s)}</span>
            <span role="cell" class="text-right tabular-nums">{pctText(s.slot_share)}</span>
          </div>
        {/each}
      </div>
      {@render quiet('Slots: each time a spawn point spawns, it picks one of its slots. “3 of 4” means three of its four slots hold this rock; slot share is the chance of the pick, by the slots’ weights.')}
      {@render quiet('Spots roll the base curve: the data does not say which system a spot is in, so no override is applied.')}
    </section>
  {/if}

</article>
