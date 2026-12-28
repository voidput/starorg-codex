<script lang="ts">
  /**
   * "What changed this patch" on Home (docs/plans/specs/patch-news.md): the fleet's ships and the
   * player's blueprints in the channel's current build against the build read before it, one
   * closed line each (open it for the changes). Cached data only: a build not read yet shows a
   * line and the usual Read game data button. "Hide until the next build" is kept per channel
   * on this PC (lib/patchNews.ts). Developer tools > Diff stays the full comparison.
   */
  import { untrack } from 'svelte';
  import ChevronRight from '@lucide/svelte/icons/chevron-right';
  import DatabaseZap from '@lucide/svelte/icons/database-zap';
  import EyeOff from '@lucide/svelte/icons/eye-off';
  import { Button } from '@/components/ui/button';
  import ReadProgress from '@/components/common/ReadProgress.svelte';
  import { api, toContractError } from '@/lib/contract/client';
  import type { PatchNews } from '@/lib/contract/types';
  import { changeText, hidePatchNews, newsHeadline, notComparedText, patchNewsHidden, priceFigure, rowSummary, type HideStore } from '@/lib/patchNews';
  import { app } from '@/lib/stores/app.svelte';
  import { toast } from '@/lib/stores/toast.svelte';
  import { cn } from '@/lib/utils';

  let news = $state<PatchNews | null>(null);
  /** The target key the answer is for: never another channel's card. */
  let newsFor = $state('');
  let hiddenNow = $state('');
  let reading = $state(false);

  const key = $derived(app.targetKey);
  const rev = $derived(app.rev);
  const setUp = $derived(!!app.channel?.set_up);

  $effect(() => {
    const k = key;
    void rev;
    // Only the key and the refresh count re-run it: the target object is new on every refresh.
    const t = untrack(() => app.target);
    if (!k || !t || !setUp) {
      news = null;
      return;
    }
    let stale = false;
    api
      .patchNews($state.snapshot(t))
      .then((n) => {
        if (stale) return;
        news = n;
        newsFor = k;
      })
      .catch(() => {
        // Quiet: the card is extra, Home says what is wrong with the channel.
        if (!stale) news = null;
      });
    return () => {
      stale = true;
    };
  });

  const storage = (): HideStore | null => {
    try {
      return typeof localStorage === 'undefined' ? null : localStorage;
    } catch {
      return null;
    }
  };
  const shown = $derived(news && newsFor === key ? news : null);
  const hidden = $derived.by(() => {
    if (!shown || !app.target) return true;
    if (hiddenNow === `${key}|${shown.build}`) return true;
    return patchNewsHidden(storage(), app.target.install, app.target.channel, shown.build);
  });
  const notCompared = $derived(shown ? notComparedText(shown.not_compared) : null);

  function hide() {
    const t = app.target;
    if (!shown?.build || !t) return;
    hiddenNow = `${key}|${shown.build}`;
    if (!hidePatchNews(storage(), t.install, t.channel, shown.build)) toast('info', 'Hidden for now', 'It could not be kept, so it shows again next time.');
    document.getElementById('main')?.focus();
  }

  async function readGameData() {
    const t = app.target;
    if (!t) return;
    reading = true;
    try {
      await api.readGameData($state.snapshot(t));
      await app.refresh();
    } catch (e) {
      toast('error', 'Could not read the game data', toContractError(e).message);
    } finally {
      reading = false;
    }
  }
</script>

{#if shown && !hidden}
  <section aria-labelledby="patch-news-title" class="bg-card chamfer-md chamfer-edge relative mx-auto mb-4 max-w-[1240px] border px-4 py-3">
    <div class="flex flex-wrap items-center justify-between gap-2">
      <h2 id="patch-news-title" class="text-[14px] font-medium">What changed this patch</h2>
      {#if shown.build}
        <Button variant="ghost" size="sm" class="pointer-coarse:min-h-11" onclick={hide}><EyeOff aria-hidden="true" /> Hide until the next build</Button>
      {/if}
    </div>
    <p class="text-muted-foreground mt-1 text-[12.5px]">{newsHeadline(shown)}</p>
    {#if shown.state === 'not-read'}
      <div class="mt-2 flex flex-wrap items-center gap-2">
        <Button size="sm" variant="outline" disabled={reading || app.busy} onclick={readGameData}>
          <DatabaseZap class={cn(reading && 'animate-pulse motion-reduce:animate-none')} aria-hidden="true" />
          {reading ? 'Reading game data…' : 'Read game data'}
        </Button>
        {#if reading}<ReadProgress class="basis-full" />{/if}
      </div>
    {:else if shown.rows.length}
      <ul class="mt-2 grid gap-1 text-[12.5px]">
        {#each shown.rows as r (`${r.what}|${r.id}`)}
          <li>
            <details class="group">
              <summary class="hover:text-foreground focus-visible:ring-ring/60 flex cursor-pointer list-none items-baseline gap-1.5 rounded-sm outline-none focus-visible:ring-2 [&::-webkit-details-marker]:hidden">
                <ChevronRight class="size-3.5 shrink-0 self-center transition-transform group-open:rotate-90 motion-reduce:transition-none" aria-hidden="true" />
                <span class="font-medium">{r.name}</span>
                <span class="text-muted-foreground text-[11.5px]">{r.what === 'ship' ? 'Ship' : 'Blueprint'}</span>
                {#if rowSummary(r)}<span class="text-muted-foreground min-w-0">{rowSummary(r)}</span>{/if}
                {#if priceFigure(r)}<span class="text-muted-foreground shrink-0 text-[11.5px] tabular-nums" title="Cheapest shop price, from UEX (player-reported)">{priceFigure(r)}</span>{/if}
              </summary>
              {#if r.changes.length}
                <ul class="mt-1 mb-1.5 ml-5 grid gap-0.5">
                  {#each r.changes as c, i (i)}
                    <li><span class="text-muted-foreground">{c.label}:</span> {changeText(c)}</li>
                  {/each}
                </ul>
              {/if}
            </details>
          </li>
        {/each}
      </ul>
    {/if}
    {#if notCompared}
      <p class="text-muted-foreground mt-2 text-[12px]">{notCompared}</p>
    {/if}
  </section>
{/if}
