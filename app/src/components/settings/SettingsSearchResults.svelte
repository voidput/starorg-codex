<script lang="ts">
  /** Settings: "Find a setting" results. Picking one opens its category and points at it, or its page (the stream overlay). */
  import Wrench from '@lucide/svelte/icons/wrench';
  import { Button } from '@/components/ui/button';
  import Empty from '@/components/common/Empty.svelte';
  import { SETTINGS_CATEGORIES, hiddenDevMatchText, markParts, resultsTitle, searchSettings } from '@/lib/settings';
  import { revealSetting } from '@/lib/settingsNav.svelte';
  import { pluginPackages } from '@/lib/stores/pluginPackages.svelte';
  import { app } from '@/lib/stores/app.svelte';
  import { relay } from '@/lib/stores/relay.svelte';
  import { lan } from '@/lib/stores/lan.svelte';

  let { query, onclear }: { query: string; onclear: () => void } = $props();
  const r = $derived(searchSettings(query, app.settings?.advanced.developer_mode ?? false, relay.on, lan.available, pluginPackages.private));
  lan.ensure();
  const catName = (id: string) => SETTINGS_CATEGORIES.find((c) => c.id === id)?.name ?? id;
</script>

<div class="grid gap-3">
  <div class="grid gap-0.5">
    <h2 class="text-lg font-bold" role="status">{resultsTitle(r.hits.length, query)}</h2>
    {#if r.hits.length}<p class="text-muted-foreground">Pick one to open its category.</p>{/if}
  </div>
  {#if r.hits.length}
    <ul class="grid gap-1.5" aria-label="Matching settings">
      {#each r.hits as e (e.id)}
        <li>
          <button
            type="button"
            class="bg-card hover:border-primary/50 focus-visible:ring-ring/60 grid w-full grid-cols-[minmax(0,1fr)_auto] items-center gap-x-3 gap-y-0.5 rounded-lg border px-3.5 py-2.5 text-left outline-none focus-visible:ring-2"
            onclick={() => (e.page ? app.go(e.page) : void revealSetting(e.cat, e.anchor))}
          >
            <span class="font-semibold">{#each markParts(e.label, query) as p, i (i)}{#if p.hit}<mark class="bg-primary/30 text-foreground rounded-sm">{p.text}</mark>{:else}{p.text}{/if}{/each}</span>
            <span class="text-primary row-span-2 text-right font-mono text-[11px]">{e.page ? 'Cockpit' : catName(e.cat)} › {e.sec}</span>
            <span class="text-muted-foreground text-xs">{#each markParts(e.one, query) as p, i (i)}{#if p.hit}<mark class="bg-primary/30 text-foreground rounded-sm">{p.text}</mark>{:else}{p.text}{/if}{/each}</span>
          </button>
        </li>
      {/each}
    </ul>
  {:else}
    <div class="rounded-xl border border-dashed">
      <Empty>
        No setting matches "{query.trim()}". Try a shorter word, or browse the categories.
        {#snippet action()}<Button variant="outline" size="sm" onclick={onclear}>Clear search</Button>{/snippet}
      </Empty>
    </div>
  {/if}
  {#if r.hiddenDev > 0}
    <p class="text-muted-foreground flex items-center gap-2 text-xs"><Wrench class="size-3.5" aria-hidden="true" />{hiddenDevMatchText(r.hiddenDev)}</p>
  {/if}
</div>
