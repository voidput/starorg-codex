<script lang="ts">
  /**
   * The telemetry display's bar (docs/plans/specs/telemetry-display-window.md): one row on a wide
   * window, two when upright. Left to right:
   * - the drag handle (the borderless window has no title bar): grip, title, link state, channel,
   *   the "Now" word and the short place. A press moves the window (`startDragging`, also for a
   *   touch); while fullscreen it does nothing and says so;
   * - the page tabs (WAI-ARIA tabs: Left, Right, Home, End move and select);
   * - Mute for alert sounds (only with "In app + sound"), Fullscreen / Exit fullscreen, and Close.
   * Every control has an icon and a text label; nothing depends on hover.
   */
  import GripVertical from '@lucide/svelte/icons/grip-vertical';
  import Maximize from '@lucide/svelte/icons/maximize';
  import Minimize from '@lucide/svelte/icons/minimize';
  import X from '@lucide/svelte/icons/x';
  import ToneBadge from '@/components/common/ToneBadge.svelte';
  import SoundMuteButton from '@/components/telemetry/SoundMuteButton.svelte';
  import type { StatusTone } from '@/lib/format';
  import { DISPLAY_PAGES, DISPLAY_PAGE_LABELS, stepPage, type DisplayPage } from '@/lib/display';
  import { cn } from '@/lib/utils';

  let {
    page,
    link,
    channel,
    now,
    place,
    fullscreen,
    onpage,
    onfullscreen,
    onclose,
    ondrag,
  }: {
    page: DisplayPage;
    /** The link badge (or Replay). */
    link: { tone: StatusTone; label: string } | null;
    channel: string | null;
    /** The game context in one word ("Pilot", "On foot"...). */
    now: string | null;
    /** The short place (the last two parts of the frame's place, or Game.log's). */
    place: string | null;
    fullscreen: boolean;
    onpage: (p: DisplayPage) => void;
    onfullscreen: () => void;
    onclose: () => void;
    ondrag: () => void;
  } = $props();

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

  /** A press on the handle moves the window (mouse, pen or touch); not while fullscreen. */
  function onDown(e: PointerEvent) {
    if (fullscreen || (e.pointerType === 'mouse' && e.button !== 0)) return;
    ondrag();
  }
</script>

<header class="td-bar @container/bar bg-card/80 flex flex-wrap items-center gap-2 border-b px-2 py-1.5">
  <div
    class={cn('td-handle flex min-h-11 min-w-0 flex-1 basis-full flex-wrap items-center gap-x-3 gap-y-0.5 rounded-lg px-2 @min-[1100px]/bar:basis-0 @min-[1100px]/bar:flex-nowrap', fullscreen ? 'cursor-default' : 'cursor-grab active:cursor-grabbing')}
    data-tauri-drag-region={fullscreen ? undefined : ''}
    onpointerdown={onDown}
    role="group"
    aria-label={fullscreen ? 'Telemetry display (fullscreen: exit fullscreen to move the window)' : 'Telemetry display: press and drag here to move the window'}
  >
    <GripVertical class={cn('size-5 shrink-0', fullscreen ? 'text-muted-foreground/40' : 'text-muted-foreground')} aria-hidden="true" />
    <span class="font-display shrink-0 text-[14px] font-semibold tracking-wide">Telemetry</span>
    {#if link}<ToneBadge tone={link.tone} label={link.label} />{/if}
    {#if channel}<span class="shrink-0 text-[13px]"><span class="text-muted-foreground">Channel</span> <span class="font-medium">{channel}</span></span>{/if}
    {#if now}<span class="shrink-0 text-[13px]"><span class="text-muted-foreground">Now:</span> <span class="font-medium">{now}</span></span>{/if}
    {#if place}<span class="text-muted-foreground min-w-0 truncate text-[13px]">{place}</span>{/if}
    {#if !fullscreen}<span class="text-muted-foreground ml-auto hidden shrink-0 text-[12px] @min-[1100px]/bar:inline">Drag here to move</span>{/if}
  </div>

  <div bind:this={list} role="tablist" aria-label="Pages" tabindex="-1" class="flex flex-1 items-center gap-2 @min-[1100px]/bar:flex-none" onkeydown={onKey}>
    {#each DISPLAY_PAGES as p (p)}
      <button
        id="td-tab-{p}"
        type="button"
        role="tab"
        aria-selected={page === p}
        aria-controls="td-panel-{p}"
        tabindex={page === p ? 0 : -1}
        class={cn(
          'focus-visible:ring-ring/60 inline-flex h-11 min-w-[5.5rem] flex-1 items-center @min-[1100px]/bar:min-w-[7.5rem] justify-center rounded-lg border px-3 text-[14px] font-medium outline-none focus-visible:ring-2',
          page === p ? 'border-primary/60 bg-primary/15 text-foreground' : 'text-muted-foreground bg-transparent',
        )}
        onclick={() => go(p)}>{DISPLAY_PAGE_LABELS[p]}</button
      >
    {/each}
  </div>

  <div class="ml-auto flex items-center gap-2">
    <SoundMuteButton touch />
    <button type="button" class="focus-visible:ring-ring/60 inline-flex h-11 items-center gap-2 rounded-lg border px-3 text-[14px] font-medium outline-none focus-visible:ring-2" onclick={onfullscreen}>
      {#if fullscreen}<Minimize class="size-5" aria-hidden="true" /> Exit fullscreen{:else}<Maximize class="size-5" aria-hidden="true" /> Fullscreen{/if}
    </button>
    <button type="button" class="focus-visible:ring-ring/60 inline-flex h-11 items-center gap-2 rounded-lg border px-3 text-[14px] font-medium outline-none focus-visible:ring-2" onclick={onclose}>
      <X class="size-5" aria-hidden="true" /> Close
    </button>
  </div>
</header>
