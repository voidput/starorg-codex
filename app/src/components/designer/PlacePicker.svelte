<script lang="ts">
  /**
   * The tabs of a drawn page's places that hold several panels, as rows of keys beside the drawing:
   * a draft's drawing is inert, so its own strips of tabs cannot be pressed. Nothing without such a
   * place. `tabsOf`: as the drawing's (DesignPage.svelte), which shows what is picked here.
   */
  import { Button } from '@/components/ui/button';
  import { panelsIn, type DesignPage } from '@/lib/designer/designs';
  import { openTab } from '@/lib/designer/placeTabs';
  import { openTabs } from '@/lib/designer/openTabs.svelte';
  import type { Panel } from '@/lib/designer/panel';

  let { page, tabsOf, panelOf, missing, large = false }: { page: DesignPage; tabsOf: string; panelOf: (ref: string) => Panel | null; missing: (ref: string) => string; /** For a touch screen. */ large?: boolean } = $props();

  const places = $derived(page.panels.filter((x) => x.tabs).map((x) => ({ id: x.id, refs: panelsIn(x), open: openTab(panelsIn(x), openTabs.get(tabsOf, x.id)) })));
  const nameOf = (ref: string) => {
    const p = panelOf(ref);
    return p ? (p.title ?? p.name) : missing(ref);
  };
</script>

{#each places as x, i (x.id)}
  <div class="flex min-w-0 flex-wrap items-center gap-1" role="group" aria-label={places.length > 1 ? `Tabs of place ${i + 1}` : 'Tabs in one place'} data-place-picker={x.id}>
    <span class="text-muted-foreground mr-1 text-[12px]" aria-hidden="true">{places.length > 1 ? `Tabs ${i + 1}` : 'Tabs'}</span>
    {#each x.refs as ref (ref)}<Button size="xs" variant={ref === x.open ? 'secondary' : 'ghost'} class={['max-w-full min-w-0', large ? 'min-h-11 min-w-11 px-3 text-[13px]' : 'pointer-coarse:min-h-11']} aria-pressed={ref === x.open} onclick={() => openTabs.set(tabsOf, x.id, ref)}><span class="truncate">{nameOf(ref)}</span></Button>{/each}
  </div>
{/each}
