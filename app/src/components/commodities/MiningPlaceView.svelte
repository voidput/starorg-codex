<script lang="ts">
  /**
   * The Mining tab "By place": one body or belt and every resource that spawns there, ship
   * first, then ROC, then hand, most common first within each. A resource name opens it
   * in the "By resource" view. Shares compare within one mining kind only (hand groups and
   * ship groups are weighed differently in the files).
   */
  import type { PlaceSummary } from '@/lib/contract/types';
  import { bodyFacts, groundList, groundText, kindLabel, patchText } from '@/lib/mining';
  import { pctText } from '@/lib/sources';
  import { cn } from '@/lib/utils';

  let { p, onmineral }: { p: PlaceSummary; onmineral: (id: string) => void } = $props();

  const kinds = $derived([...new Set(p.ores.map((o) => o.kind ?? ''))]);
  const facts = $derived(bodyFacts(p.body_info));
  /** The place's rocks come from its planet file (Nyx I from 5.0): ground and density in
   *  place of patch share and patch size, which that file does not give. */
  const planetFile = $derived(p.ores.some((o) => Array.isArray(o.grounds) && o.grounds.length));
  const densest = (o: (typeof p.ores)[number]) => o.grounds?.[0]?.density ?? null;
</script>

<div class="grid gap-3">
  <header class="grid gap-1">
    <h2 class="m-0 text-[16px] font-semibold">{p.place}</h2>
    <p class="text-muted-foreground m-0 text-[12px]">
      {p.system ?? 'System not known'} · {p.ores.length} resource{p.ores.length === 1 ? '' : 's'}{facts.length ? ` · ${facts.join(' · ')}` : ''}
    </p>
  </header>

  {#each kinds as k (k)}
    {@const rows = p.ores.filter((o) => (o.kind ?? '') === k)}
    <section class="grid gap-1" aria-label="{kindLabel(k)}-mined resources">
      <h3 class="eyebrow text-muted-foreground m-0">{kindLabel(k)}-mined</h3>
      <div class="grid text-[13px]" role="table" aria-label="{kindLabel(k)}-mined resources at {p.place}">
        <div class="text-muted-foreground grid grid-cols-[minmax(0,1fr)_7rem_5rem_4.5rem_5rem] gap-2 border-b pb-1 text-[11px]" role="row">
          <span role="columnheader">Resource</span>
          {#if planetFile}
            <span role="columnheader" class="text-right" title="The ground with the highest density for this rock in the planet's file (an estimate: no file says density means where it spawns most)">Mostly on (est.)</span>
            <span role="columnheader" class="text-right" title="The planet file's density for this rock on that ground. Its unit is not stated; it compares rocks of this planet only">Density</span>
          {:else}
            <span role="columnheader" class="text-right" title="Of the {kindLabel(k).toLowerCase()}-mined patches here, the share that are this rock">Of patches</span>
            <span role="columnheader" class="text-right" title="Rocks in one patch">Patch size</span>
          {/if}
          <span role="columnheader" class="text-right" title="Most of the rock that is this resource">Up to</span>
          <span role="columnheader" class="text-right" title="Estimated share of rolls at 700 or more">≥ 700 (est.)</span>
        </div>
        {#each rows as o (o.mineral + (o.kind ?? ''))}
          <div class="grid grid-cols-[minmax(0,1fr)_7rem_5rem_4.5rem_5rem] items-baseline gap-2 border-b py-1 last:border-0" role="row">
            <span role="cell" class="min-w-0 truncate">
              <button type="button" class="hover:text-primary focus-visible:ring-ring/60 rounded-sm text-left underline-offset-2 outline-none hover:underline focus-visible:ring-2" onclick={() => onmineral(o.mineral)}>{o.name}</button>
              {#if o.tier}<span class="text-muted-foreground text-[11px]"> · {o.tier}</span>{/if}
            </span>
            {#if planetFile}
              <span role="cell" class={cn('truncate text-right', !groundText(o) && 'text-muted-foreground')} title={groundList(o) || undefined}>{groundText(o) || '–'}</span>
              <span role="cell" class={cn('text-right tabular-nums', densest(o) === null && 'text-muted-foreground')}>{densest(o) ?? '–'}</span>
            {:else}
              <span role="cell" class={cn('text-right tabular-nums', o.patch_share === null && 'text-muted-foreground')}>{o.patch_share !== null ? pctText(o.patch_share) : '–'}</span>
              <span role="cell" class={cn('text-right tabular-nums', !o.patch && 'text-muted-foreground')}>{patchText(o.patch)}</span>
            {/if}
            <span role="cell" class={cn('text-right tabular-nums', o.max_percent === null && 'text-muted-foreground')}>{o.max_percent !== null ? `${o.max_percent}%` : '–'}</span>
            <span role="cell" class={cn('text-right tabular-nums', (o.high === null || !o.high_trusted) && 'text-muted-foreground')} title={o.high !== null && !o.high_trusted ? 'Not comparable: quality scale below 1 or curve not known' : undefined}>{o.high !== null ? pctText(o.high) : '–'}</span>
          </div>
        {/each}
      </div>
    </section>
  {/each}
  {#if planetFile}
    <p class="text-muted-foreground m-0 text-[12px]">
      From game version 5.0 this planet's rocks are placed by its own file, by ground type, with a density per ground and no spawn table, so there is no share of patches or patch size. Rows are densest first. The hand-mined rocks the star map text lists here are in no file read.
    </p>
  {/if}
  <p class="text-muted-foreground m-0 text-[12px]">Shares compare within one mining kind. A resource that is in two rocks here shows its more common one; open it for every rock and the full table.</p>
</div>
