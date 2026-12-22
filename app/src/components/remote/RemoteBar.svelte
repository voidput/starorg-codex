<script lang="ts">
  /**
   * The paired page's bar: title, link state, the "Now" word and place, the page tabs (Actions
   * only for a device the PC allows to press), and "This device" (its name, the PC it is
   * paired with, Forget this device). No window controls: the browser owns those.
   */
  import Smartphone from '@lucide/svelte/icons/smartphone';
  import ToneBadge from '@/components/common/ToneBadge.svelte';
  import type { ShellBar } from '@/components/telemetry/display/DisplayShell.svelte';
  import { DISPLAY_PAGES, DISPLAY_PAGE_LABELS } from '@/lib/display';
  import { cn } from '@/lib/utils';

  /** A tab of the paired page: the display's pages, and Actions. */
  type Tab = (typeof DISPLAY_PAGES)[number] | 'actions';

  let {
    page,
    bar,
    showActions = false,
    onpage,
    ondevice,
  }: { page: Tab | 'device'; bar: ShellBar; showActions?: boolean; onpage: (p: Tab) => void; ondevice: () => void } = $props();

  const tabs = $derived<Tab[]>(showActions ? [...DISPLAY_PAGES, 'actions'] : [...DISPLAY_PAGES]);
  const label = (t: Tab) => (t === 'actions' ? 'Actions' : DISPLAY_PAGE_LABELS[t]);

  let list = $state<HTMLDivElement | null>(null);
  function go(p: Tab) {
    onpage(p);
    list?.querySelector<HTMLButtonElement>(`#td-tab-${p}`)?.focus();
  }
  function onKey(e: KeyboardEvent) {
    const i = Math.max(0, tabs.indexOf(page as Tab));
    const next = e.key === 'ArrowRight' ? tabs[Math.min(tabs.length - 1, i + 1)] : e.key === 'ArrowLeft' ? tabs[Math.max(0, i - 1)] : e.key === 'Home' ? tabs[0] : e.key === 'End' ? tabs[tabs.length - 1] : null;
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
    <button
      type="button"
      class={cn('focus-visible:ring-ring/60 ml-auto inline-flex h-11 items-center gap-2 rounded-lg px-2 text-[14px] outline-none focus-visible:ring-2', page === 'device' ? 'text-foreground bg-primary/15' : 'text-muted-foreground')}
      aria-pressed={page === 'device'}
      onclick={ondevice}
    >
      <Smartphone class="size-5" aria-hidden="true" /> This device
    </button>
  </div>
  <div bind:this={list} role="tablist" aria-label="Pages" tabindex="-1" class="flex flex-1 items-center gap-2" onkeydown={onKey}>
    {#each tabs as p (p)}
      <button
        id="td-tab-{p}"
        type="button"
        role="tab"
        aria-selected={page === p}
        aria-controls="td-panel-{p}"
        tabindex={page === p || (!(tabs as string[]).includes(page) && p === tabs[0]) ? 0 : -1}
        class={cn(
          'focus-visible:ring-ring/60 inline-flex h-11 min-w-[4.5rem] flex-1 items-center justify-center rounded-lg border px-3 text-[15px] font-medium outline-none focus-visible:ring-2',
          page === p ? 'border-primary/60 bg-primary/15 text-foreground' : 'text-muted-foreground bg-transparent',
        )}
        onclick={() => go(p)}>{label(p)}</button
      >
    {/each}
  </div>
</header>
