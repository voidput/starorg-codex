<script lang="ts">
  /**
   * The paired page's bar: title, link state, the "Now" word and place, the page tabs, and
   * "Unpair" (forgets this PC in this browser). No window controls: the browser owns those.
   */
  import Unlink from '@lucide/svelte/icons/unlink';
  import ToneBadge from '@/components/common/ToneBadge.svelte';
  import type { ShellBar } from '@/components/telemetry/display/DisplayShell.svelte';
  import { DISPLAY_PAGES, DISPLAY_PAGE_LABELS, stepPage, type DisplayPage } from '@/lib/display';
  import { cn } from '@/lib/utils';

  let { page, bar, onpage, onunpair }: { page: DisplayPage; bar: ShellBar; onpage: (p: DisplayPage) => void; onunpair: () => void } = $props();

  let list = $state<HTMLDivElement | null>(null);
  function go(p: DisplayPage) {
    onpage(p);
    list?.querySelector<HTMLButtonElement>(`#td-tab-${p}`)?.focus();
  }
  function onKey(e: KeyboardEvent) {
    const next = e.key === 'ArrowRight' ? stepPage(page, 1) : e.key === 'ArrowLeft' ? stepPage(page, -1) : e.key === 'Home' ? DISPLAY_PAGES[0] : e.key === 'End' ? DISPLAY_PAGES[DISPLAY_PAGES.length - 1] : null;
    if (!next) return;
    e.preventDefault();
    go(next);
  }
</script>

<header class="bg-card/80 flex flex-wrap items-center gap-2 border-b px-2 py-1.5 pt-[max(0.375rem,env(safe-area-inset-top))]">
  <div class="flex min-h-11 min-w-0 flex-1 basis-full flex-wrap items-center gap-x-3 gap-y-0.5 px-2">
    <span class="font-display shrink-0 text-[15px] font-semibold tracking-wide">Telemetry</span>
    {#if bar.link}<ToneBadge tone={bar.link.tone} label={bar.link.label} />{/if}
    {#if bar.now}<span class="shrink-0 text-[14px]"><span class="text-muted-foreground">Now:</span> <span class="font-medium">{bar.now}</span></span>{/if}
    {#if bar.place}<span class="text-muted-foreground min-w-0 truncate text-[14px]">{bar.place}</span>{/if}
    <button type="button" class="text-muted-foreground focus-visible:ring-ring/60 ml-auto inline-flex h-11 items-center gap-2 rounded-lg px-2 text-[14px] outline-none focus-visible:ring-2" onclick={onunpair}>
      <Unlink class="size-5" aria-hidden="true" /> Unpair
    </button>
  </div>
  <div bind:this={list} role="tablist" aria-label="Pages" tabindex="-1" class="flex flex-1 items-center gap-2" onkeydown={onKey}>
    {#each DISPLAY_PAGES as p (p)}
      <button
        id="td-tab-{p}"
        type="button"
        role="tab"
        aria-selected={page === p}
        aria-controls="td-panel-{p}"
        tabindex={page === p ? 0 : -1}
        class={cn(
          'focus-visible:ring-ring/60 inline-flex h-11 min-w-[5.5rem] flex-1 items-center justify-center rounded-lg border px-3 text-[15px] font-medium outline-none focus-visible:ring-2',
          page === p ? 'border-primary/60 bg-primary/15 text-foreground' : 'text-muted-foreground bg-transparent',
        )}
        onclick={() => go(p)}>{DISPLAY_PAGE_LABELS[p]}</button
      >
    {/each}
  </div>
</header>
