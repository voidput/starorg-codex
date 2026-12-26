<script lang="ts">
  /**
   * Plan view, nothing selected: the raw materials of one craft of every listed blueprint you do
   * not own (maybe owned counts as not owned), summed the Wikelo way (lib/bpmaterials.ts) and
   * shown in the Wikelo "Everything you need" card. Amounts only, no prices. Ticks and picks are
   * kept per channel on this PC and dropped when the build changes. The recipes are asked for
   * once the list settles (a short wait while the search is typed). A failed refresh keeps the
   * last sum of the channel (dimmed) under the error; an error is only shown for the list asked
   * for now, never an older list's or another channel's.
   */
  import { untrack } from 'svelte';
  import DatabaseZap from '@lucide/svelte/icons/database-zap';
  import { Button } from '@/components/ui/button';
  import { Skeleton } from '@/components/ui/skeleton';
  import ReadProgress from '@/components/common/ReadProgress.svelte';
  import TotalsCard from '@/components/wikelo/TotalsCard.svelte';
  import { api, toContractError, type ContractError } from '@/lib/contract/client';
  import type { BlueprintMaterials, ChannelRef } from '@/lib/contract/types';
  import { planTargets } from '@/lib/miningTargets';
  import { miningTargets } from '@/lib/stores/miningTargets.svelte';
  import Crosshair from '@lucide/svelte/icons/crosshair';
  import { loadPlanMarks, materialsText, planLoad, planMaterials, planPick, planTick, savePlanMarks } from '@/lib/bpmaterials';
  import type { MarksStore, TradeMarks } from '@/lib/wikelo';
  import { toast } from '@/lib/stores/toast.svelte';
  import { app } from '@/lib/stores/app.svelte';
  import { cn } from '@/lib/utils';

  let {
    target,
    keys,
  }: {
    target: ChannelRef;
    /** The listed blueprints you do not own (`materialKeys`). */
    keys: string[];
  } = $props();

  const WAIT = 250;
  const scope = $derived(`${target.install}/${target.channel}`);
  const keysText = $derived(keys.join('\n'));
  let data = $state.raw<BlueprintMaterials | null>(null);
  let dataFor = $state('');
  /** The last error, with the request it was for. */
  let failed = $state.raw<{ e: ContractError; for: string } | null>(null);
  /** Bumped by "Try again" and after "Read game data": asks again for the same list. */
  let retry = $state(0);
  const want = $derived(`${scope}\n${keysText}`);
  $effect(() => {
    const w = want;
    void retry;
    if (!keysText) return;
    const req = untrack(() => ({ target: { install: target.install, channel: target.channel }, keys: [...keys] }));
    let stale = false;
    const timer = setTimeout(
      () => {
        api
          .blueprintMaterials(req.target, req.keys)
          .then((d) => {
            if (stale) return;
            data = d;
            dataFor = w;
            failed = null;
          })
          .catch((e) => {
            if (!stale) failed = { e: toContractError(e), for: w };
          });
      },
      untrack(() => (data ? WAIT : 0)),
    );
    return () => {
      stale = true;
      clearTimeout(timer);
    };
  });
  const load = $derived(planLoad({ want, scope, dataFor, failedFor: failed?.for ?? null }));
  /** The answer stays while the next one loads or after a failed refresh (dimmed), never another channel's. */
  const shown = $derived(data && load.keep ? data : null);
  const fresh = $derived(load.fresh);
  const error = $derived(load.failed ? (failed?.e ?? null) : null);
  function again() {
    failed = null;
    retry++;
  }
  let reading = $state(false);
  async function readGameData() {
    reading = true;
    try {
      await api.readGameData({ install: target.install, channel: target.channel });
      await app.refresh();
      again();
    } catch (e) {
      toast('error', 'Could not read the game data', toContractError(e).message);
    } finally {
      reading = false;
    }
  }

  const storage = (): MarksStore | null => {
    try {
      return typeof localStorage === 'undefined' ? null : localStorage;
    } catch {
      return null;
    }
  };
  const build = $derived(shown?.build ?? null);
  const marksKey = $derived(shown ? `${scope}|${build}` : '');
  /** Read once per channel and build (the key is a primitive); edits since then win. */
  const loaded = $derived.by(() => (marksKey ? loadPlanMarks(storage(), untrack(() => scope), untrack(() => build)) : { picks: {}, got: [] }));
  let edited = $state<{ key: string; m: TradeMarks } | null>(null);
  const current = $derived(edited && edited.key === marksKey ? edited.m : loaded);
  const got = $derived(new Set(current.got));
  const sum = $derived(shown && shown.state === 'ready' ? planMaterials(shown.blueprints, current.picks) : null);
  let hl = $state<string | null>(null);

  function setMarks(m: TradeMarks) {
    if (!marksKey) return;
    edited = { key: marksKey, m };
    savePlanMarks(storage(), scope, build, m);
  }
  function pick(slot: string, i: number) {
    if (!sum) return;
    const picks = planPick(sum.plan, current.picks, slot, i);
    if (picks) setMarks({ ...current, picks });
  }
  const tick = (row: string, on: boolean) => setMarks({ ...current, got: planTick(current.got, row, on) });
  function resetGot() {
    const rows = new Set(sum?.plan.rows.map((r) => r.id));
    setMarks({ ...current, got: current.got.filter((g) => !rows.has(g)) });
  }
  async function copy(): Promise<boolean> {
    if (!sum) return false;
    try {
      await navigator.clipboard.writeText(materialsText(sum.counted, sum.plan.rows));
      return true;
    } catch {
      toast('error', 'Could not copy the list', 'The clipboard is not available.');
      return false;
    }
  }
  const plural = (n: number, one: string) => `${n} ${one}${n === 1 ? '' : 's'}`;

  /** "Mine these": the sum's SCU resources not ticked, to the channel's ore targets. */
  const toMine = $derived(sum ? planTargets(sum.plan.rows, got) : []);
  function mineThese() {
    if (!toMine.length) return;
    miningTargets.add(scope, toMine);
    toast('success', `${plural(toMine.length, 'resource')} added to mining targets`, 'Mining shows them under Targets.', { label: 'Open Mining', run: () => app.go('mining') });
  }
</script>

<section class="grid gap-2 text-left" aria-label="Materials for the list" aria-busy={keys.length > 0 && load.busy}>
  {#if keys.length && error && shown}
    <div class="text-muted-foreground flex flex-wrap items-center gap-2 rounded-lg border border-dashed px-3 py-2.5 text-[12.5px]" role="alert">
      <span class="min-w-0 flex-1">Could not update the materials: {error.message.replace(/\.$/, '')}. What shows below is for the list as it was before.</span>
      <Button size="sm" variant="outline" onclick={again}>Try again</Button>
    </div>
  {/if}
  {#if !keys.length}
    <p class="text-muted-foreground rounded-lg border border-dashed px-3 py-2.5 text-[12.5px]"><b class="text-foreground font-semibold">Materials:</b> nothing to gather: you own every blueprint in the list.</p>
  {:else if error && !shown}
    <div class="text-muted-foreground flex flex-wrap items-center gap-2 rounded-lg border border-dashed px-3 py-2.5 text-[12.5px]" role="alert">
      <span class="min-w-0 flex-1">Could not read the recipes: {error.message}</span>
      <Button size="sm" variant="outline" onclick={again}>Try again</Button>
    </div>
  {:else if !shown}
    <Skeleton class="h-5 w-40" />
    <Skeleton class="h-44 w-full" />
  {:else if shown.state === 'missing' || shown.state === 'outdated'}
    <div class="text-muted-foreground flex flex-wrap items-center gap-2 rounded-lg border border-dashed px-3 py-2.5 text-[12.5px]">
      <p class="min-w-0 flex-1"><b class="text-foreground font-semibold">Materials:</b> the game data of {target.channel} {shown.state === 'outdated' ? 'needs reading again for this version (another version of StarOrg Codex read it; Activity says why)' : 'is not read yet'}. Read it (a minute or two, nothing in the game changes) and the raw materials of the list show here.</p>
      <Button size="sm" variant="outline" disabled={reading} onclick={readGameData}>
        <DatabaseZap class={cn(reading && 'animate-pulse motion-reduce:animate-none')} aria-hidden="true" />
        {reading ? 'Reading game data…' : 'Read game data'}
      </Button>
      {#if reading}<ReadProgress class="basis-full" />{/if}
    </div>
  {:else if sum && sum.counted}
    <div class="transition-opacity motion-reduce:transition-none" class:opacity-60={!fresh}>
      <TotalsCard
        plan={sum.plan}
        {got}
        {hl}
        handIns={sum.counted}
        ongot={tick}
        onresetgot={resetGot}
        onpick={pick}
        onhl={(r) => (hl = r)}
        oncopy={copy}
        idBase="bp-plan"
        subtitle="Raw materials for one craft of {sum.counted === 1 ? 'the listed blueprint' : `each of the ${sum.counted} listed blueprints`} you do not own, summed"
        note="Tick what you already have. Ticks and picks are kept for {target.channel} on this PC until the build changes."
      />
    </div>
    {#if toMine.length}
      <div class="flex flex-wrap items-center gap-2 text-[12px]">
        <Button size="sm" variant="outline" onclick={mineThese}><Crosshair aria-hidden="true" /> Mine these</Button>
        <span class="text-muted-foreground">Adds the {plural(toMine.length, 'resource')} not ticked to your mining targets for {target.channel}.</span>
      </div>
    {/if}
    {#if sum.noRecipe.length}
      <p class="text-muted-foreground text-[11.5px]">{plural(sum.noRecipe.length, 'blueprint')} in the list {sum.noRecipe.length === 1 ? 'has' : 'have'} no recipe in the game data of {shown.build ?? target.channel}: not in the sum.</p>
    {/if}
  {:else}
    <p class="text-muted-foreground rounded-lg border border-dashed px-3 py-2.5 text-[12.5px]">
      <b class="text-foreground font-semibold">Materials:</b>
      no recipe for the listed blueprints in the game data of {shown.build ?? target.channel}.
    </p>
  {/if}
</section>
