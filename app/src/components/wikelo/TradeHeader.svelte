<script lang="ts">
  /**
   * The top of a trade: what it is called, how often you can do it, Wikelo's line, and a
   * "You get" row (the reward, any blueprints it awards, reputation). Crafts and fabricator time
   * sit on the right on wide panels. A reward read from the trade's name is said so.
   */
  import Rocket from '@lucide/svelte/icons/rocket';
  import Crosshair from '@lucide/svelte/icons/crosshair';
  import Shirt from '@lucide/svelte/icons/shirt';
  import Package from '@lucide/svelte/icons/package';
  import Handshake from '@lucide/svelte/icons/handshake';
  import ScrollText from '@lucide/svelte/icons/scroll-text';
  import Star from '@lucide/svelte/icons/star';
  import TriangleAlert from '@lucide/svelte/icons/triangle-alert';
  import type { WikeloTrade } from '@/lib/contract/types';
  import { durationText, limitText, qty, repeatsName, type TradePlan } from '@/lib/wikelo';

  let { trade, plan, name, internal }: { trade: WikeloTrade; plan: TradePlan; name: string; internal: boolean } = $props();

  const KIND_ICON = { ship: Rocket, weapon: Crosshair, armour: Shirt, item: Package, favour: Handshake } as const;
  const RewardIcon = $derived(KIND_ICON[trade.summary.kind as keyof typeof KIND_ICON] ?? Package);

  const meta = $derived(
    [
      repeatsName(trade.summary.title, name) ? '' : `Wikelo's trade “${trade.summary.title}”`,
      limitText(trade.summary.max_per_player),
      trade.hand_ins.length > 1 || plan.crafted ? `${trade.hand_ins.length} hand-in${trade.hand_ins.length === 1 ? '' : 's'}${plan.crafted ? ', crafted' : ''}` : '',
    ].filter(Boolean),
  );
  const rewards = $derived(trade.rewards.length ? trade.rewards.map((r) => (r.amount > 1 ? `${qty(r.amount)} × ${r.name}` : r.name)) : trade.summary.rewards);
  const rep = $derived(
    trade.reputation
      .filter((r) => r.amount)
      .map((r) => {
        const who = (r.faction ?? '').replace(/^FactionReputation_/, '').replace(/_/g, ' ');
        return `${r.amount! > 0 ? '+' : ''}${qty(r.amount!)} ${who ? `${who} ` : ''}reputation`;
      }),
  );
  /** A blueprint pool with no names is a raw record name: shown in Developer mode only. */
  const bps = $derived(
    trade.blueprints.flatMap((b) => {
      const chance = b.chance !== null && b.chance < 1 ? ` (${Math.round(b.chance * 100)}% chance)` : '';
      if (b.blueprints.length) return b.blueprints.map((n) => `${n}${chance}`);
      return [internal ? `${b.pool}${chance}` : `A blueprint${chance}`];
    }),
  );
</script>

<header class="grid gap-x-5 gap-y-1.5 border-b pb-4 @min-[760px]:grid-cols-[minmax(0,1fr)_auto]">
  <div class="min-w-0">
    <h2 id="wikelo-trade-title" class="m-0 text-[19px] leading-tight font-bold">{name}</h2>
    {#if meta.length}<p class="text-muted-foreground m-0 mt-0.5 text-[12.5px]">{meta.join(' · ')}</p>{/if}
  </div>
  <p class="text-muted-foreground m-0 hidden text-right text-[12px] whitespace-nowrap @min-[760px]:block">
    {#if plan.crafted}
      <span class="block"><b class="mono text-foreground text-[15px]">{qty(plan.crafts)}</b> crafts</span>
      {#if plan.seconds}<span class="block">{durationText(plan.seconds)} at the fabricator</span>{/if}
    {:else}
      <span class="block"><b class="mono text-foreground text-[15px]">{plan.rows.length}</b> material{plan.rows.length === 1 ? '' : 's'}</span>
      <span class="block">nothing to craft</span>
    {/if}
  </p>
  {#if trade.summary.reward_guessed}
    <p class="border-warning/35 bg-warning/5 text-warning col-span-full m-0 flex items-start gap-2 rounded-md border px-2.5 py-1.5 text-[12.5px]">
      <TriangleAlert class="mt-0.5 size-3.5 shrink-0" aria-hidden="true" />
      <span>The game files name no reward for this trade. “{trade.summary.rewards.join(', ')}” is read from the trade's name.</span>
    </p>
  {/if}
  {#if trade.description}
    <p class="col-span-full m-0 text-[13px] whitespace-pre-line"><span class="text-muted-foreground">Wikelo:</span> {trade.description}</p>
  {/if}
  <div class="col-span-full mt-1.5 flex flex-wrap items-center gap-1.5">
    <span class="eyebrow text-muted-foreground mr-1">You get</span>
    {#each rewards.length ? rewards : ['Reward not named in the game files'] as r, i (i)}
      <span class="border-primary/45 bg-primary/10 text-primary inline-flex h-[26px] max-w-full items-center gap-1.5 rounded-md border px-2.5 text-[12.5px] font-semibold">
        <RewardIcon class="size-3.5 shrink-0" aria-hidden="true" /><span class="truncate">{r}</span>
      </span>
    {/each}
    {#each bps as b, i (i)}
      <span class="bg-background/40 inline-flex h-[26px] max-w-full items-center gap-1.5 rounded-md border px-2.5 text-[12.5px]" title="The game files do not say when in the trade you get it">
        <ScrollText class="text-muted-foreground size-3.5 shrink-0" aria-hidden="true" /><span class="truncate">Blueprint: {b}</span><sup class="text-muted-foreground" aria-hidden="true">*</sup>
      </span>
    {/each}
    {#each rep as r, i (i)}
      <span class="bg-background/40 inline-flex h-[26px] items-center gap-1.5 rounded-md border px-2.5 text-[12.5px]">
        <Star class="text-muted-foreground size-3.5 shrink-0" aria-hidden="true" />{r}
      </span>
    {/each}
  </div>
</header>
