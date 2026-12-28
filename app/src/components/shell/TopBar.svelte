<script lang="ts">
  /**
   * Top bar (UI redesign mock, docs/plans/specs/ui-ux-redesign.md): the app's name, one tab per
   * group of pages ("what are you here to do"), and the search that reaches every page and
   * command (Ctrl+K). A tab opens the page of its group that was open last, else its first one.
   * The sidebar under it lists only the pages of the open group.
   */
  import Search from '@lucide/svelte/icons/search';
  import { flatItems, type NavGroup, type ScreenId } from '@/lib/nav';

  let { groups, current, ongo, onsearch, waiting = 0 }: { groups: NavGroup[]; current: ScreenId; ongo: (id: ScreenId) => void; onsearch: () => void; /** Drafts of the player's assistant that wait on the Cockpits page (marked on its tab). */ waiting?: number } = $props();
  const waits = $derived(waiting ? `${waiting} ${waiting === 1 ? 'draft waits' : 'drafts wait'} in Cockpits` : null);

  const keyOf = (g: NavGroup) => g.id ?? 'home';
  const has = (g: NavGroup, id: ScreenId) => flatItems([g]).some((i) => i.id === id);
  const open = $derived(groups.find((g) => has(g, current)));
  /** The page each group was left on, for this run of the app. */
  let last = $state<Record<string, ScreenId>>({});
  $effect(() => {
    if (open) last[keyOf(open)] = current;
  });
  function pick(g: NavGroup) {
    const kept = last[keyOf(g)];
    ongo(kept && has(g, kept) ? kept : g.items[0]!.id);
  }
  const mac = typeof navigator !== 'undefined' && /Mac/i.test(navigator.platform);

  // A narrow window: the tabs scroll (no bar). The open tab is kept in view, and a fade on the cut
  // side says more tabs are there. No smooth scroll: the app keeps motion out.
  let strip = $state<HTMLElement>();
  let cutLeft = $state(false);
  let cutRight = $state(false);
  function measure() {
    if (!strip) return;
    cutLeft = strip.scrollLeft > 1;
    cutRight = strip.scrollLeft + strip.clientWidth < strip.scrollWidth - 1;
  }
  const openKey = $derived(open ? keyOf(open) : null);
  function reveal() {
    if (!strip) return;
    if (openKey) strip.querySelector<HTMLElement>(`[data-top-tab="${openKey}"]`)?.scrollIntoView({ block: 'nearest', inline: 'nearest' });
    measure();
  }
  // The strip and its tabs change size with the window, the tabs listed and the web font loading.
  $effect(() => {
    if (!strip) return;
    void groups.length;
    const ro = new ResizeObserver(() => reveal());
    ro.observe(strip);
    for (const t of strip.children) ro.observe(t);
    return () => ro.disconnect();
  });
  $effect(() => {
    void openKey;
    reveal();
  });
  const fade = $derived(
    cutLeft || cutRight ? `linear-gradient(to right, ${cutLeft ? 'transparent, var(--foreground) 32px' : 'var(--foreground)'}, ${cutRight ? 'var(--foreground) calc(100% - 32px), transparent' : 'var(--foreground)'})` : undefined,
  );
</script>

<div class="bg-sidebar border-sidebar-border flex h-12 shrink-0 items-stretch gap-3 border-b pr-3 pl-3">
  <div class="flex shrink-0 items-center gap-2.5 select-none">
    <img src="/logo.png" alt="" class="size-7" width="28" height="28" />
    <span class="eyebrow text-primary text-[12px]">StarOrg Codex</span>
  </div>
  <nav bind:this={strip} class="flex min-w-0 flex-1 items-stretch overflow-x-auto [scrollbar-width:none]" style:mask-image={fade} style:-webkit-mask-image={fade} aria-label="Sections" onscroll={measure}>
    {#each groups as g (keyOf(g))}
      <button type="button" class="toptab" data-top-tab={keyOf(g)} aria-current={open === g ? 'true' : undefined} onclick={() => pick(g)}>
        {g.label ?? 'Home'}
        {#if g.id === 'screens' && waits}<span class="bg-primary ml-1.5 size-1.5 shrink-0 rounded-full" title={waits} aria-hidden="true"></span><span class="sr-only">({waits})</span>{/if}
      </button>
    {/each}
  </nav>
  <button type="button" class="topsearch my-2 flex w-64 shrink items-center gap-2 px-2.5 max-xl:w-9 max-xl:justify-center max-xl:px-0" aria-label="Search pages and commands" title="Search or jump to ({mac ? '⌘' : 'Ctrl'} K)" onclick={onsearch}>
    <Search class="size-4 shrink-0" aria-hidden="true" />
    <span class="flex-1 truncate text-left text-[13px] max-xl:hidden">Search or jump to…</span>
    <kbd class="mono max-xl:hidden">{mac ? '⌘' : 'Ctrl'} K</kbd>
  </button>
</div>
