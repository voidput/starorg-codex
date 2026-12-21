<script lang="ts">
  /**
   * "Everything you need": the raw materials of the whole trade, summed, each with a tick for
   * "gathered" and a progress bar. Slots with a choice are picked here too (the same pick as in
   * the recipe). Copy list puts the list on the clipboard. Ticks and picks are kept per trade
   * on this PC by the screen. The Blueprints page's Plan materials reuse it with their own
   * wording (`subtitle`, `note`) and ids (`idBase`); without them it reads as a trade's.
   */
  import Copy from '@lucide/svelte/icons/copy';
  import Check from '@lucide/svelte/icons/check';
  import { Button } from '@/components/ui/button';
  import { amountShort, amountText, durationText, qty, type TradePlan } from '@/lib/wikelo';
  import { cn } from '@/lib/utils';

  let {
    plan,
    got,
    hl,
    handIns,
    ongot,
    onresetgot,
    onpick,
    onhl,
    oncopy,
    subtitle,
    note = 'Tick what you already have. Ticks and picks are kept per trade on this PC.',
    idBase = 'wk',
  }: {
    plan: TradePlan;
    got: ReadonlySet<string>;
    hl: string | null;
    handIns: number;
    ongot: (row: string, on: boolean) => void;
    onresetgot: () => void;
    onpick: (slot: string, i: number) => void;
    onhl: (row: string | null) => void;
    oncopy: () => Promise<boolean>;
    /** The line under the title; default: what the trade's sum covers. */
    subtitle?: string;
    /** The line under Copy list. */
    note?: string;
    /** Prefix of the card's element ids and radio-group names (one card per page each). */
    idBase?: string;
  } = $props();

  const done = $derived(plan.rows.filter((r) => got.has(r.id)).length);
  const n = $derived(plan.rows.length);
  let copied = $state(false);
  let copyTimer: ReturnType<typeof setTimeout> | undefined;
  async function copy() {
    if (!(await oncopy())) return;
    copied = true;
    clearTimeout(copyTimer);
    copyTimer = setTimeout(() => (copied = false), 1400);
  }
  $effect(() => () => clearTimeout(copyTimer));
  const lower = (l: string | null) => (l ? l.toLowerCase() : 'part');
</script>

<div class="min-w-0">
  <div class="mb-2.5 flex items-baseline justify-between gap-2.5">
    <h3 class="eyebrow text-muted-foreground m-0">To gather</h3>
    <span class="text-muted-foreground text-[12px]">{n} material{n === 1 ? '' : 's'}</span>
  </div>
  <section
    class="border-primary/40 from-primary/[0.07] to-card rounded-[10px] border bg-gradient-to-b from-0% to-[140px] shadow-[0_0_0_1px_color-mix(in_srgb,var(--primary)_8%,transparent)]"
    aria-labelledby="{idBase}-totals-title"
  >
    <div class="border-b px-4 pt-3.5 pb-2.5">
      <h4 id="{idBase}-totals-title" class="m-0 text-[15px] font-bold">Everything you need</h4>
      <p class="text-muted-foreground m-0 mt-0.5 text-[12px]">
        {subtitle ?? (plan.crafted ? `Raw materials for the whole trade, summed across ${handIns === 2 ? 'both hand-ins' : handIns === 1 ? 'the hand-in' : `all ${handIns} hand-ins`}` : 'For the whole trade')}
      </p>
      <div class="text-muted-foreground mt-2.5 flex items-center gap-2.5 text-[12px]">
        <span class="bg-secondary h-1.5 flex-1 overflow-hidden rounded-full" role="progressbar" aria-label="Gathered" aria-valuemin={0} aria-valuemax={n} aria-valuenow={done}>
          <span class="bg-success block h-full rounded-full transition-[width] motion-reduce:transition-none" style="width: {n ? (done / n) * 100 : 0}%"></span>
        </span>
        <span class="whitespace-nowrap"><b class="mono text-foreground">{done}/{n}</b> gathered</span>
        {#if done}
          <button type="button" class="text-primary focus-visible:ring-ring/60 rounded outline-none hover:underline focus-visible:ring-2" onclick={onresetgot}>Reset</button>
        {/if}
      </div>
    </div>

    <ul class="m-0 grid list-none gap-0.5 p-2">
      {#each plan.rows as r (r.id)}
        {@const on = got.has(r.id)}
        <li>
          <label
            class={cn(
              'grid cursor-pointer grid-cols-[1rem_4.25rem_minmax(0,1fr)_auto] items-center gap-2 rounded-md px-2 py-1.5 has-[:focus-visible]:ring-2 has-[:focus-visible]:ring-ring/60',
              hl === r.id ? 'bg-accent/55' : 'hover:bg-accent/55',
            )}
            onpointerenter={() => onhl(r.id)}
            onpointerleave={() => onhl(null)}
          >
            <input type="checkbox" class="peer sr-only" checked={on} onchange={(e) => ongot(r.id, e.currentTarget.checked)} aria-label="Gathered: {amountText(r)}" />
            <span class={cn('grid size-4 place-items-center rounded-[4px] border-[1.5px]', on ? 'border-success bg-success text-background' : 'border-input')} aria-hidden="true">
              {#if on}<Check class="size-3" strokeWidth={3} />{/if}
            </span>
            <span class={cn('mono text-right text-[14px] font-bold whitespace-nowrap', on && 'text-muted-foreground')}>
              {qty(r.amount)}<small class="text-muted-foreground ml-0.5 text-[11px] font-medium">{r.unit === 'SCU' ? 'SCU' : '×'}</small>
            </span>
            <span class="min-w-0">
              <span class={cn('text-[13.5px] font-medium', on && 'text-muted-foreground line-through')}>{r.name}</span>
              {#if r.picked}<span class="mono border-primary/45 text-primary ml-1.5 rounded-[3px] border px-1 align-[1px] text-[10px] font-semibold">YOUR PICK</span>{/if}
              <small class="text-muted-foreground block truncate text-[11px]" title={r.uses.join(', ')}>{plan.crafted && r.uses[0] !== 'hand in as is' ? `for ${r.uses.join(', ')}` : r.uses.join(', ')}</small>
            </span>
            {#if r.min_quality !== null}
              <span class="mono border-warning/40 text-warning rounded border px-1 text-[10.5px] font-semibold whitespace-nowrap" title="Lowest quality the blueprint takes">Q {qty(r.min_quality)}+</span>
            {:else}<span></span>{/if}
          </label>
        </li>
      {/each}
    </ul>

    {#each plan.choices as c (c.id)}
      <fieldset class="border-input mx-2 mb-1.5 rounded-lg border border-dashed px-2.5 py-2">
        <legend class="sr-only">{c.owner}, {lower(c.label)}: bring any {c.pick} of</legend>
        <p class="text-muted-foreground m-0 mb-1.5 text-[12px]" aria-hidden="true"><b class="text-foreground font-semibold">{c.owner}</b>{' · '}{lower(c.label)}: bring any {c.pick} of</p>
        <div class="grid gap-1 @min-[380px]:flex @min-[380px]:flex-wrap">
          {#each c.options as o, k (k)}
            {@const on = c.chosen.includes(k)}
            <label
              class={cn(
                'flex h-[30px] min-w-0 flex-1 cursor-pointer items-center gap-1.5 rounded-md border px-2 text-[12px] whitespace-nowrap has-[:focus-visible]:ring-2 has-[:focus-visible]:ring-ring/60 @min-[380px]:justify-center',
                on ? 'border-primary bg-primary/12 text-primary' : 'hover:border-input',
              )}
              title={amountText(o)}
            >
              <input class="sr-only" type={c.pick === 1 ? 'radio' : 'checkbox'} name="{idBase}-tot-{c.id}" checked={on} onchange={() => onpick(c.id, k)} />
              <b class="mono">{amountShort(o)}</b><span class="truncate">{o.name}</span>
            </label>
          {/each}
        </div>
      </fieldset>
    {/each}

    <div class="grid gap-2 border-t px-4 pt-2.5 pb-3.5">
      {#if plan.seconds}
        <p class="text-muted-foreground m-0 flex items-center justify-between text-[12.5px]">
          <span>Fabricator time, all crafts</span><b class="mono text-foreground font-semibold">{durationText(plan.seconds)}</b>
        </p>
      {/if}
      <div>
        <Button variant="outline" size="sm" class={cn(copied && 'border-success/50 text-success')} onclick={copy}>
          {#if copied}<Check aria-hidden="true" />{:else}<Copy aria-hidden="true" />{/if}
          {copied ? 'Copied' : 'Copy list'}
        </Button>
      </div>
      <p class="text-muted-foreground m-0 text-[11.5px]">{note}</p>
    </div>
  </section>
</div>
