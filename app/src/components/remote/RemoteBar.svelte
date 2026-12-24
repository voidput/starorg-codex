<script lang="ts">
  /**
   * The paired page's bar: the link as a dot and a word, the "Now" word and place on one line
   * that shortens to fit, the page tabs (Screens only for a device the PC shows screens on, Actions
   * only for one it allows to press), and
   * "This device" (its name, the PC it is paired with, Forget this device; its icon alone on a
   * narrow phone). One row where it fits, 48 px in all as the display's bar (44 px targets, 2 px
   * above and below, a hairline drawn inside); on a narrow upright phone the tabs get their own
   * row and scroll sideways. No window controls: the browser owns those, except "Full screen"
   * (lib/remote/view.ts `fullscreenButton`): only where the browser offers the Fullscreen API
   * (not iPhone Safari), its words and `aria-pressed` following `fullscreenchange`; a refused
   * request leaves a short note for 4 s under the bar (out of the flow), never an error.
   */
  import { onMount } from 'svelte';
  import Maximize from '@lucide/svelte/icons/maximize';
  import Minimize from '@lucide/svelte/icons/minimize';
  import Smartphone from '@lucide/svelte/icons/smartphone';
  import { fullscreenButton, fullscreenFailText } from '@/lib/remote/view';
  import type { ShellBar } from '@/components/telemetry/display/DisplayShell.svelte';
  import { DISPLAY_PAGES, DISPLAY_PAGE_LABELS } from '@/lib/display';
  import { cn } from '@/lib/utils';

  /** A tab of the paired page: the display's pages, Screens and Actions. */
  type Tab = (typeof DISPLAY_PAGES)[number] | 'screens' | 'actions';

  let {
    page,
    bar,
    showActions = false,
    showScreens = false,
    onpage,
    ondevice,
  }: { page: Tab | 'device'; bar: ShellBar; showActions?: boolean; showScreens?: boolean; onpage: (p: Tab) => void; ondevice: () => void } = $props();

  const tabs = $derived<Tab[]>([...DISPLAY_PAGES, ...(showScreens ? (['screens'] as const) : []), ...(showActions ? (['actions'] as const) : [])]);
  const label = (t: Tab) => (t === 'actions' ? 'Actions' : t === 'screens' ? 'Screens' : DISPLAY_PAGE_LABELS[t]);
  /** The link as a dot and a word (as the display's bar). */
  const DOT: Record<string, string> = { success: 'bg-success', warning: 'bg-warning', info: 'bg-info', muted: 'bg-muted-foreground', destructive: 'bg-destructive' };
  const DOT_TEXT: Record<string, string> = { success: 'text-success', warning: 'text-warning', info: 'text-info', muted: 'text-muted-foreground', destructive: 'text-destructive' };

  // ---- Full screen: only where the browser has it -------------------------------------------
  let fsEnabled = $state<unknown>(false);
  let fsActive = $state(false);
  let fsNote = $state<string | null>(null);
  const fs = $derived(fullscreenButton(fsEnabled, fsActive));
  onMount(() => {
    fsEnabled = document.fullscreenEnabled;
    const sync = () => (fsActive = !!document.fullscreenElement);
    sync();
    document.addEventListener('fullscreenchange', sync);
    return () => document.removeEventListener('fullscreenchange', sync);
  });
  $effect(() => {
    if (!fsNote) return;
    const t = setTimeout(() => (fsNote = null), 4000);
    return () => clearTimeout(t);
  });
  function toggleFullscreen() {
    fsNote = null;
    // Leaving or entering: a failure says which (it did not close, or did not open).
    const exiting = !!document.fullscreenElement;
    const failed = fullscreenFailText(exiting);
    let p: Promise<void> | void;
    try {
      p = exiting ? document.exitFullscreen() : document.documentElement.requestFullscreen();
    } catch {
      fsNote = failed;
      return;
    }
    // Older engines return nothing; a refusal rejects: swallowed with the note.
    void Promise.resolve(p).catch(() => (fsNote = failed));
  }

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

<!-- One slim row where it fits (a phone lying down, a tablet): status, tabs, This device; on a
     narrow upright phone the tabs take their own row under it, a segmented control that scrolls
     sideways when the words do not fit. Laid out by the bar's own width (@container/rbar). The
     markup is in the one-row order (tabs, then This device), so Tab follows what is seen; only
     the narrow two-row layout reorders. -->
<header class="rb @container/rbar bg-card/80 relative flex shrink-0 flex-wrap items-center gap-x-2 gap-y-1 px-2 py-0.5 pt-[max(2px,env(safe-area-inset-top))] shadow-[inset_0_-1px_0_var(--color-border)]">
  <div class="flex min-h-11 min-w-0 flex-1 items-center gap-x-2.5 px-1">
    <span class="font-display hidden shrink-0 text-[13px] font-semibold tracking-wide @[56rem]/rbar:inline">Telemetry</span>
    {#if bar.link}
      <span class={cn('inline-flex shrink-0 items-center gap-1.5 text-[13px] font-medium', DOT_TEXT[bar.link.tone] ?? 'text-muted-foreground')} data-link-state>
        <span class={cn('size-2 shrink-0 rounded-full', DOT[bar.link.tone] ?? 'bg-muted-foreground')} aria-hidden="true"></span>{bar.link.label}
      </span>
    {/if}
    <span class="text-muted-foreground min-w-0 truncate text-[13px]" data-bar-line>
      {#if bar.now}<span><span class="sr-only">Now: </span><span class="text-foreground font-medium">{bar.now}</span></span>{/if}{#if bar.now && bar.place}<span aria-hidden="true">{' · '}</span>{/if}{#if bar.place}<span>{bar.place}</span>{/if}
    </span>
  </div>
  <div
    bind:this={list}
    role="tablist"
    aria-label="Pages"
    tabindex="-1"
    class="rb-tabs bg-muted/40 order-3 flex min-w-0 basis-full items-center gap-2 overflow-x-auto rounded-lg @[40rem]/rbar:order-none @[40rem]/rbar:basis-auto"
    onkeydown={onKey}
  >
    {#each tabs as p (p)}
      <button
        id="td-tab-{p}"
        type="button"
        role="tab"
        aria-selected={page === p}
        aria-controls="td-panel-{p}"
        tabindex={page === p || (!(tabs as string[]).includes(page) && p === tabs[0]) ? 0 : -1}
        class={cn(
          'focus-visible:ring-ring/60 inline-flex h-11 min-w-11 flex-1 shrink-0 items-center justify-center rounded-md px-3 text-[13px] font-medium whitespace-nowrap outline-none focus-visible:ring-2 @[40rem]/rbar:flex-none',
          page === p ? 'bg-primary/20 text-foreground inset-ring-primary/60 inset-ring' : 'text-muted-foreground bg-transparent',
        )}
        onclick={() => go(p)}>{label(p)}</button
      >
    {/each}
  </div>
  {#if fs.show}
    <button
      type="button"
      class={cn('focus-visible:ring-ring/60 order-2 inline-flex h-11 min-w-11 shrink-0 items-center justify-center gap-2 rounded-lg px-2 text-[13px] outline-none focus-visible:ring-2 @[40rem]/rbar:order-none', fs.pressed ? 'text-foreground bg-primary/15' : 'text-muted-foreground')}
      aria-pressed={fs.pressed}
      aria-label={fs.label}
      data-fullscreen
      onclick={toggleFullscreen}
    >
      {#if fs.pressed}<Minimize class="size-5" aria-hidden="true" />{:else}<Maximize class="size-5" aria-hidden="true" />{/if}<span class="hidden @[56rem]/rbar:inline" aria-hidden="true">{fs.label}</span>
    </button>
  {/if}
  <button
    type="button"
    class={cn('focus-visible:ring-ring/60 order-2 inline-flex h-11 min-w-11 shrink-0 items-center justify-center gap-2 rounded-lg px-2 text-[13px] outline-none focus-visible:ring-2 @[40rem]/rbar:order-none', page === 'device' ? 'text-foreground bg-primary/15' : 'text-muted-foreground')}
    aria-pressed={page === 'device'}
    aria-label="This device"
    onclick={ondevice}
  >
    <Smartphone class="size-5" aria-hidden="true" /><span class="hidden @[30rem]/rbar:inline" aria-hidden="true">This device</span>
  </button>
  {#if fsNote}<p class="bg-card text-foreground absolute top-full right-2 z-30 mt-1 rounded-md border px-2.5 py-1.5 text-[13px] shadow-sm" role="status">{fsNote}</p>{/if}
</header>

<style>
  /* The tabs scroll sideways on a narrow phone: a finger pans them, a tap still selects. */
  .rb-tabs {
    scrollbar-width: none;
    touch-action: pan-x;
    overscroll-behavior-x: contain;
  }
  .rb-tabs::-webkit-scrollbar {
    display: none;
  }
</style>
