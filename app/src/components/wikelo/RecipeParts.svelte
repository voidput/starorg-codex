<script lang="ts">
  /**
   * The slots of one blueprint (SUBSTRATE, LATTICE, …) with what each asks for. A slot with a
   * choice shows its options as radio buttons (check boxes when it takes several); the pick is
   * the one the totals count. A crafted option shows its own slots below it. Gathered materials
   * are struck through; hovering a material lights it up here and in the totals.
   */
  import Hammer from '@lucide/svelte/icons/hammer';
  import type { WikeloRecipe } from '@/lib/contract/types';
  import { amountShort, chosenOf, durationText, qty, type Picks } from '@/lib/wikelo';
  import { cn } from '@/lib/utils';
  import RecipeParts from './RecipeParts.svelte';

  let {
    recipe,
    path,
    picks,
    got,
    hl,
    onpick,
    onhl,
  }: {
    recipe: WikeloRecipe;
    path: string;
    picks: Picks;
    got: ReadonlySet<string>;
    hl: string | null;
    onpick: (slot: string, i: number) => void;
    onhl: (row: string | null) => void;
  } = $props();

  const rowId = (o: { key: string; unit: string }) => `${o.key}|${o.unit}`;
  const label = (l: string | null) => (l ? l.charAt(0) + l.slice(1).toLowerCase() : 'Part');
</script>

<div class="grid">
  {#each recipe.parts as part, j (j)}
    {@const slot = `${path}.p${j}`}
    {@const choice = part.pick < part.options.length}
    {@const chosen = choice ? chosenOf(picks, slot, part.pick, part.options.length) : []}
    <div class="grid gap-x-3 gap-y-0.5 border-t py-1.5 first:border-t-0 @min-[460px]:grid-cols-[9rem_minmax(0,1fr)]">
      <div class="pt-1">
        <span class="mono text-muted-foreground block text-[10.5px] font-semibold tracking-[0.08em] uppercase">{label(part.label)}</span>
        {#if choice}<span class="text-warning block text-[11px]">Pick {part.pick} of {part.options.length}</span>{/if}
      </div>
      <div class="grid min-w-0" role={choice ? (part.pick === 1 ? 'radiogroup' : 'group') : undefined} aria-label={choice ? `${label(part.label)}: pick ${part.pick} of ${part.options.length}` : undefined}>
        {#each part.options as o, k (k)}
          {@const id = rowId(o)}
          {@const on = !choice || chosen.includes(k)}
          {@const done = on && got.has(id)}
          {@const lit = on && hl === id}
          {#snippet line()}
            <span class={cn('mono min-w-16 text-right text-[12.5px] font-semibold whitespace-nowrap', done || !on ? 'text-muted-foreground' : 'text-foreground', done && 'line-through')}>{amountShort(o)}</span>
            <span class={cn('min-w-0 truncate', (done || !on) && 'text-muted-foreground', done && 'line-through')}>{o.name}</span>
            {#if o.min_quality !== null}<span class="mono border-warning/40 text-warning rounded border px-1 text-[10.5px] font-semibold whitespace-nowrap" title="Lowest quality the blueprint takes">Q {qty(o.min_quality)}+</span>{/if}
            {#if o.recipe}<span class="text-muted-foreground inline-flex items-center gap-1 text-[11.5px] whitespace-nowrap"><Hammer class="size-3" aria-hidden="true" />{qty(o.recipe.crafts)} crafts{o.recipe.seconds ? ` · ${durationText(o.recipe.seconds)}` : ''}</span>{/if}
          {/snippet}
          {#if choice}
            <label
              class={cn(
                '-ml-2 flex min-w-0 cursor-pointer items-center gap-2 rounded-[5px] border border-dashed border-transparent px-2 py-[3px] hover:border-input has-[:focus-visible]:ring-2 has-[:focus-visible]:ring-ring/60',
                lit && 'bg-primary/15 shadow-[inset_0_0_0_1px_color-mix(in_srgb,var(--primary)_45%,transparent)]',
              )}
              onpointerenter={() => onhl(on ? id : null)}
              onpointerleave={() => onhl(null)}
            >
              <input
                class="peer sr-only"
                type={part.pick === 1 ? 'radio' : 'checkbox'}
                name="wk-{slot}"
                checked={on}
                onchange={() => onpick(slot, k)}
              />
              <span class={cn('grid size-3.5 shrink-0 place-items-center border-[1.5px]', part.pick === 1 ? 'rounded-full' : 'rounded-[3px]', on ? 'border-primary' : 'border-input')} aria-hidden="true">
                {#if on}<span class={cn('bg-primary size-1.5', part.pick === 1 ? 'rounded-full' : 'rounded-[1px]')}></span>{/if}
              </span>
              {@render line()}
            </label>
          {:else}
            <!-- svelte-ignore a11y_no_static_element_interactions -->
            <div
              class={cn('-ml-2 flex min-w-0 items-center gap-2 rounded-[5px] px-2 py-[3px]', lit && 'bg-primary/15 shadow-[inset_0_0_0_1px_color-mix(in_srgb,var(--primary)_45%,transparent)]')}
              onpointerenter={() => onhl(o.recipe ? null : id)}
              onpointerleave={() => onhl(null)}
            >
              {@render line()}
            </div>
          {/if}
          {#if o.recipe && on}
            <div class="border-border/70 mb-1 ml-2 border-l pl-3">
              <RecipeParts recipe={o.recipe} path="{slot}.o{k}" {picks} {got} {hl} {onpick} {onhl} />
            </div>
          {/if}
        {/each}
      </div>
    </div>
  {/each}
  {#if recipe.more_tiers || recipe.other_blueprints}
    <p class="text-muted-foreground m-0 border-t pt-1.5 text-[11.5px]">
      {[recipe.more_tiers ? 'The blueprint has more tiers; the first is shown.' : '', recipe.other_blueprints ? `${recipe.other_blueprints} other blueprint${recipe.other_blueprints === 1 ? '' : 's'} also make it; the first is shown.` : '']
        .filter(Boolean)
        .join(' ')}
    </p>
  {/if}
</div>
