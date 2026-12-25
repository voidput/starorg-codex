<script lang="ts">
  /**
   * Sidebar (spec 9.3): grouped nav, collapses to icons, resizable 168-384 px by drag or arrow keys
   * on the handle. Alt+1..9 jump from anywhere (App).
   * The Cockpit group is a small tree: a parent opens its own page, and a separate arrow beside it
   * opens or closes its branch (remembered; going to a page opens the branch it is in, or its own). Up and
   * Down move over the shown items, Right opens a branch or moves into it, Left closes it or
   * moves to the parent, Home and End (lib/navTree.ts; roving focus). It is navigation, so every
   * item is a plain button in nested lists, the arrow says `aria-expanded`, not role=tree.
   * As icons only it shows the parents alone; one with pages under it opens them as a menu.
   * A way of sharing that is off is dimmed, and says so. "Experimental" is in the tooltip and for
   * screen readers only: a mark would cut the name at the default width; the page itself says it.
   * In a narrow window (under 768 CSS px: a portrait half, a column) it is an icon rail; the
   * expand button opens it over the page until a screen is picked, Escape or a click outside.
   * The saved width and collapsed state are the wide window's and stay untouched there.
   */
  import House from '@lucide/svelte/icons/house';
  import Sparkles from '@lucide/svelte/icons/sparkles';
  import Table2 from '@lucide/svelte/icons/table-2';
  import Wrench from '@lucide/svelte/icons/wrench';
  import Archive from '@lucide/svelte/icons/archive';
  import Store from '@lucide/svelte/icons/store';
  import Boxes from '@lucide/svelte/icons/boxes';
  import Gem from '@lucide/svelte/icons/gem';
  import PackageOpen from '@lucide/svelte/icons/package-open';
  import Gift from '@lucide/svelte/icons/gift';
  import BookOpenCheck from '@lucide/svelte/icons/book-open-check';
  import Rocket from '@lucide/svelte/icons/rocket';
  import ScrollText from '@lucide/svelte/icons/scroll-text';
  import Settings from '@lucide/svelte/icons/settings';
  import Binary from '@lucide/svelte/icons/binary';
  import Sheet from '@lucide/svelte/icons/sheet';
  import GitCompare from '@lucide/svelte/icons/git-compare';
  import FolderTree from '@lucide/svelte/icons/folder-tree';
  import Gauge from '@lucide/svelte/icons/gauge';
  import ClipboardList from '@lucide/svelte/icons/clipboard-list';
  import Share2 from '@lucide/svelte/icons/share-2';
  import Lightbulb from '@lucide/svelte/icons/lightbulb';
  import PencilRuler from '@lucide/svelte/icons/pencil-ruler';
  import PanelLeftClose from '@lucide/svelte/icons/panel-left-close';
  import PanelLeftOpen from '@lucide/svelte/icons/panel-left-open';
  import { Button } from '@/components/ui/button';
  import ChevronRight from '@lucide/svelte/icons/chevron-right';
  import AppWindow from '@lucide/svelte/icons/app-window';
  import Radio from '@lucide/svelte/icons/radio';
  import Smartphone from '@lucide/svelte/icons/smartphone';
  import Cast from '@lucide/svelte/icons/cast';
  import Joystick from '@lucide/svelte/icons/joystick';
  import MonitorSmartphone from '@lucide/svelte/icons/monitor-smartphone';
  import { DropdownMenu } from 'bits-ui';
  import { NAV_OPEN_KEY, findNav, flatItems, navGroups, parentOf, parseOpenBranches, shownItems, type CockpitParts, type NavItem, type ScreenId } from '@/lib/nav';
  import { stepTree } from '@/lib/navTree';
  import { cn } from '@/lib/utils';

  let {
    current = $bindable<ScreenId>('home'),
    version = '',
    dev = false,
    telemetry = null,
    parts = undefined,
    off = [],
    waiting = 0,
  }: { current: ScreenId; version?: string; dev?: boolean; /** Live telemetry is on (the whole Cockpit group), off (its one entry), or not known yet (none). */ telemetry?: boolean | null; /** What the Cockpit group has besides (lib/nav.ts). */ parts?: CockpitParts; /** Ways of sharing that are off: dimmed. */ off?: readonly ScreenId[]; /** Drafts of the player's assistant that wait on the Cockpits page. */ waiting?: number } = $props();
  const mark = (id: ScreenId) => (id === 'tele-screens' && waiting ? `${waiting} ${waiting === 1 ? 'draft waits' : 'drafts wait'}` : null);

  const icons = { home: House, enhancements: Sparkles, strings: Table2, patches: Wrench, blueprints: BookOpenCheck, ships: Rocket, shops: Store, commodities: Boxes, mining: Gem, loot: PackageOpen, wikelo: Gift, telemetry: Gauge, 'tele-missions': ClipboardList, 'tele-sharing': Share2, 'share-bridge': AppWindow, 'share-relay': Radio, 'share-lan': Smartphone, 'share-overlay': Cast, 'tele-screens': MonitorSmartphone, 'tele-view': MonitorSmartphone, 'tele-designer': PencilRuler, devices: Lightbulb, joysticks: Joystick, backups: Archive, activity: ScrollText, settings: Settings, explorer: Binary, datasets: Sheet, diff: GitCompare, files: FolderTree } as const;
  const NAV = $derived(navGroups(dev, telemetry, parts));
  const NAV_ITEMS = $derived(flatItems(NAV));

  const stored = (() => {
    try {
      return localStorage.getItem(NAV_OPEN_KEY);
    } catch {
      return null;
    }
  })();
  let open = $state<ScreenId[]>(parseOpenBranches(stored));
  function setOpen(id: ScreenId, on: boolean) {
    if (on === open.includes(id)) return;
    open = on ? [...open, id] : open.filter((x) => x !== id);
    try {
      localStorage.setItem(NAV_OPEN_KEY, JSON.stringify(open));
    } catch {
      /* storage blocked: remembered while the app runs */
    }
  }
  /** The branch a page is in, or its own. */
  function branchOf(id: ScreenId): ScreenId | null {
    return parentOf(id) ?? (findNav(id).children?.length ? id : null);
  }
  // Going to a page opens the branch it is in, or its own. Before the first paint for the page the app opens
  // with, so nothing moves after it.
  // svelte-ignore state_referenced_locally
  let last = current;
  // svelte-ignore state_referenced_locally
  const first = branchOf(current);
  if (first) setOpen(first, true);
  $effect.pre(() => {
    const now = current;
    if (now === last) return;
    last = now;
    const p = branchOf(now);
    if (p) setOpen(p, true);
  });
  const MIN = 168;
  const MAX = 384;
  const KEY = 'starorg:sidebar';

  const saved = (() => {
    try {
      return JSON.parse(localStorage.getItem(KEY) ?? 'null') as { w: number; collapsed: boolean } | null;
    } catch {
      return null;
    }
  })();
  let width = $state(saved?.w ?? 208);
  let collapsed = $state(saved?.collapsed ?? false);
  $effect(() => {
    try {
      localStorage.setItem(KEY, JSON.stringify({ w: width, collapsed }));
    } catch {
      /* fine */
    }
  });

  /** Below this window width (CSS px, so it follows Interface size) the sidebar is a rail. */
  const NARROW = 768;
  let vw = $state(typeof window === 'undefined' ? 1200 : window.innerWidth);
  const narrow = $derived(vw < NARROW);
  /** Opened over the page in a narrow window; this session only. */
  let peek = $state(false);
  $effect(() => {
    if (!narrow) peek = false;
  });
  const rail = $derived(narrow ? !peek : collapsed);
  const overlay = $derived(narrow && peek);
  let toggleBtn = $state<HTMLElement | null>(null);
  function toggle() {
    if (narrow) peek = !peek;
    else collapsed = !collapsed;
  }
  function closePeek(focus: boolean) {
    if (!peek) return;
    peek = false;
    if (focus) toggleBtn?.focus();
  }

  let nav = $state<HTMLElement | null>(null);
  const shown = $derived(shownItems(NAV, open, rail));
  /** The one item Tab reaches: the open page, or the branch it is in when that is closed. */
  const tabStop = $derived.by(() => {
    if (shown.some((x) => x.key === current)) return current;
    const p = parentOf(current);
    return p && shown.some((x) => x.key === p) ? p : shown[0]?.key;
  });
  function onNavKey(e: KeyboardEvent) {
    const cur = (e.target as HTMLElement | null)?.closest<HTMLElement>('[data-nav-item]')?.dataset.navItem;
    if (!cur || e.altKey || e.ctrlKey || e.metaKey) return;
    // As icons only, Down on an item with a menu is still Down: Enter or Space opens the menu.
    const step = stepTree(shown, cur, e.key);
    if (!step) return;
    e.preventDefault();
    e.stopPropagation();
    if ('focus' in step) nav?.querySelector<HTMLElement>(`[data-nav-item="${step.focus}"]`)?.focus();
    else if ('expand' in step) setOpen(step.expand as ScreenId, true);
    else setOpen(step.collapse as ScreenId, false);
  }
  // The open page's entry is in view, whatever opened the page.
  $effect(() => {
    const id = tabStop;
    void rail;
    if (id && current) nav?.querySelector(`[data-nav-item="${id}"]`)?.scrollIntoView({ block: 'nearest' });
  });
  function pick(id: ScreenId) {
    current = id;
    closePeek(false);
  }
  const ITEM = 'hover:bg-sidebar-accent focus-visible:ring-ring/60 flex h-8 w-full min-w-0 items-center gap-2.5 rounded-md px-2 text-left outline-none focus-visible:ring-2 pointer-coarse:h-11';

  let dragging = false;
  function startDrag(e: PointerEvent) {
    dragging = true;
    (e.target as HTMLElement).setPointerCapture(e.pointerId);
  }
  function drag(e: PointerEvent) {
    if (dragging) width = Math.min(MAX, Math.max(MIN, e.clientX));
  }
  function handleKey(e: KeyboardEvent) {
    if (e.key === 'ArrowLeft') width = Math.max(MIN, width - 16);
    else if (e.key === 'ArrowRight') width = Math.min(MAX, width + 16);
    else return;
    e.preventDefault();
  }
</script>

{#snippet link(item: NavItem, level: number)}
  {const Icon = $derived(icons[item.id])}
  {const active = $derived(current === item.id)}
  {const inside = $derived(!active && !open.includes(item.id) && parentOf(current) === item.id)}
  <button
    type="button"
    data-nav-item={item.id}
    tabindex={tabStop === item.id ? 0 : -1}
    class={cn(ITEM, active ? 'bg-sidebar-accent text-sidebar-primary font-medium' : inside ? 'text-sidebar-primary' : off.includes(item.id) ? 'text-sidebar-foreground/60' : 'text-sidebar-foreground/85', rail && 'justify-center px-0', !rail && item.children?.length && 'gap-2 pr-1', level > 0 && 'gap-2 px-1.5 text-[12.5px]')}
    aria-current={active ? 'page' : undefined}
    aria-label={rail ? (item.badge ? `${item.label} (${item.badge.toLowerCase()})` : item.label) : undefined}
    title={rail ? (item.key ? `${item.label} (Alt+${item.key})` : item.label) : undefined}
    onclick={() => pick(item.id)}
  >
    <Icon class={cn('shrink-0', level ? 'size-3.5' : 'size-4')} aria-hidden="true" />
    {#if !rail}<span class="min-w-0 flex-1 truncate" title={item.badge ? `${item.label} (${item.badge.toLowerCase()})` : item.label}>{item.label}</span>{#if off.includes(item.id)}<span class="sr-only">(off)</span>{/if}{#if item.badge}<span class="sr-only">({item.badge.toLowerCase()})</span>{/if}{#if mark(item.id)}<span class="bg-primary size-1.5 shrink-0 rounded-full" title={mark(item.id)} aria-hidden="true"></span><span class="sr-only">({mark(item.id)})</span>{/if}{/if}
  </button>
{/snippet}

{#snippet menu(item: NavItem)}
  {const Icon = $derived(icons[item.id])}
  {const active = $derived(current === item.id || parentOf(current) === item.id)}
  <DropdownMenu.Root>
    <DropdownMenu.Trigger>
      {#snippet child({ props })}
        <button {...props} type="button" data-nav-item={item.id} tabindex={tabStop === item.id ? 0 : -1} class={cn(ITEM, 'relative justify-center px-0', active ? 'bg-sidebar-accent text-sidebar-primary' : 'text-sidebar-foreground/85')} aria-label="{item.label}{mark(item.id) ? ` (${mark(item.id)})` : ''}, and the pages under it" title={item.label}>
          <Icon class="size-4 shrink-0" aria-hidden="true" />
          <ChevronRight class="text-muted-foreground absolute right-0 size-2.5" aria-hidden="true" />
          {#if mark(item.id)}<span class="bg-primary absolute top-1 right-1 size-1.5 rounded-full" aria-hidden="true"></span>{/if}
        </button>
      {/snippet}
    </DropdownMenu.Trigger>
    <DropdownMenu.Portal>
      <DropdownMenu.Content side="right" align="start" sideOffset={6} class="bg-popover text-popover-foreground ring-foreground/10 z-50 grid min-w-52 gap-0.5 rounded-lg p-1 shadow-md ring-1 outline-none">
        {#each [item, ...(item.children ?? [])] as c, i (c.id)}
          {const CIcon = $derived(icons[c.id])}
          <DropdownMenu.Item
            class={cn('data-highlighted:bg-accent flex h-8 cursor-pointer items-center gap-2.5 rounded-md px-2 text-[13px] outline-none pointer-coarse:h-11', i === 0 ? 'font-medium' : 'pl-4', current === c.id && 'text-primary', off.includes(c.id) && 'opacity-60')}
            aria-current={current === c.id ? 'page' : undefined}
            onSelect={() => pick(c.id)}
          >
            <CIcon class="size-4 shrink-0" aria-hidden="true" />
            <span class="min-w-0 flex-1 truncate">{c.label}</span>{#if off.includes(c.id)}<span class="sr-only">(off)</span>{/if}
            {#if c.badge}<span class="sr-only">({c.badge.toLowerCase()})</span>{/if}
            {#if mark(c.id)}<span class="bg-primary size-1.5 shrink-0 rounded-full" aria-hidden="true"></span><span class="sr-only">({mark(c.id)})</span>{/if}
          </DropdownMenu.Item>
        {/each}
      </DropdownMenu.Content>
    </DropdownMenu.Portal>
  </DropdownMenu.Root>
{/snippet}

<svelte:window bind:innerWidth={vw} />

{#if overlay}
  <!-- The rail's place stays taken while the sidebar is open over the page; the page is dimmed and a click beside it closes it. -->
  <div class="w-[52px] shrink-0" aria-hidden="true"></div>
  <!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
  <div class="fixed inset-0 z-30 bg-black/40" aria-hidden="true" onclick={() => closePeek(false)}></div>
{/if}
<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
<aside
  class={cn('bg-sidebar text-sidebar-foreground border-sidebar-border relative flex shrink-0 flex-col border-r', overlay && 'absolute inset-y-0 left-0 z-40 shadow-xl')}
  style="width: {rail ? 52 : overlay ? Math.min(width, vw - 24) : width}px"
  aria-label="Main"
  onkeydown={(e) => {
    if (overlay && e.key === 'Escape') {
      e.preventDefault();
      closePeek(true);
    }
  }}
>
  <div class={cn('flex h-12 items-center gap-2 px-3', rail && 'justify-center px-0')}>
    {#if !rail}<span class="eyebrow text-primary flex-1 truncate">StarOrg Codex</span>{/if}
    <Button bind:ref={toggleBtn} variant="ghost" size="icon-sm" aria-label={rail ? 'Expand sidebar' : 'Collapse sidebar'} aria-expanded={!rail} onclick={toggle}>
      {#if rail}<PanelLeftOpen aria-hidden="true" />{:else}<PanelLeftClose aria-hidden="true" />{/if}
    </Button>
  </div>
  <!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
  <nav bind:this={nav} class="flex min-h-0 flex-1 flex-col gap-3 overflow-y-auto px-2 pb-3 [scrollbar-gutter:stable] [scrollbar-width:thin]" aria-label="Screens" onkeydown={onNavKey}>
    {#each NAV as group, gi (gi)}
      <div class="flex flex-col gap-0.5">
        {#if group.label && !rail}
          <div class="eyebrow text-muted-foreground px-2 pt-1 pb-1">{group.label}</div>
        {:else if group.label}
          <div class="bg-sidebar-border mx-2 my-1 h-px" aria-hidden="true"></div>
        {/if}
        <!-- The group's name for screen readers (in the rail its heading is a plain line). -->
        <ul class="flex flex-col gap-0.5" aria-label={group.label ?? undefined}>
          {#each group.items as item (item.id)}
            <li>
              {#if rail && item.children?.length}
                {@render menu(item)}
              {:else}
                <div class="flex items-center">
                  {@render link(item, 0)}
                  {#if !rail && item.children?.length}
                    <button
                      type="button"
                      tabindex="-1"
                      class="text-muted-foreground hover:text-sidebar-foreground hover:bg-sidebar-accent focus-visible:ring-ring/60 grid size-6 shrink-0 place-items-center rounded-md outline-none focus-visible:ring-2 pointer-coarse:size-11"
                      aria-expanded={open.includes(item.id)}
                      aria-controls="nav-{item.id}"
                      aria-label="{open.includes(item.id) ? 'Hide' : 'Show'} the pages under {item.label}"
                      onclick={() => setOpen(item.id, !open.includes(item.id))}
                    >
                      <ChevronRight class={cn('size-3.5 transition-transform motion-reduce:transition-none', open.includes(item.id) && 'rotate-90')} aria-hidden="true" />
                    </button>
                  {/if}
                </div>
                {#if !rail && item.children?.length}
                  <ul id="nav-{item.id}" class="border-sidebar-border mt-0.5 ml-3.5 flex flex-col gap-0.5 border-l pl-1" hidden={!open.includes(item.id)} aria-label="Under {item.label}">
                    {#each item.children as c (c.id)}<li>{@render link(c, 1)}</li>{/each}
                  </ul>
                {/if}
              {/if}
            </li>
          {/each}
        </ul>
      </div>
    {/each}
  </nav>
  <div class={cn('border-sidebar-border flex items-center gap-2.5 border-t px-3 py-3', rail && 'justify-center px-0')}>
    <img src="/logo.png" alt="" class="size-7" width="28" height="28" />
    {#if !rail}
      <div class="min-w-0">
        <div class="truncate text-[12px] font-semibold">StarOrg Codex</div>
        <div class="text-muted-foreground mono text-[11px]">{version ? `v${version}` : ''}</div>
      </div>
    {/if}
  </div>
  {#if !rail && !narrow}
    <!-- A focusable separator is a widget (WAI-ARIA window splitter); Svelte does not know it. -->
    <!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions -->
    <div
      role="separator"
      aria-orientation="vertical"
      aria-label="Resize sidebar"
      aria-valuemin={MIN}
      aria-valuemax={MAX}
      aria-valuenow={width}
      tabindex="0"
      class="hover:bg-primary/40 focus-visible:bg-primary/60 absolute top-0 -right-[3px] z-10 h-full w-[6px] cursor-col-resize outline-none"
      onpointerdown={startDrag}
      onpointermove={drag}
      onpointerup={() => (dragging = false)}
      onkeydown={handleKey}
    ></div>
  {/if}
</aside>

<span class="sr-only" aria-live="polite">{NAV_ITEMS.find((i) => i.id === current)?.label}</span>
