<script lang="ts">
  /**
   * Sidebar (spec 9.3): grouped nav, collapses to icons, resizable by drag (mouse, touch, pen) or
   * arrow keys and Home/End on the handle, double-click for the default; the limits and the stored
   * value are lib/sidebarWidth.ts, and a narrow window shows the saved width clamped without
   * changing it. A cog in the foot opens Settings. Alt+1..9 jump from anywhere (App).
   * A group's heading is a button that folds it. Sharing holds pages: it opens its own page, and a
   * separate arrow beside it opens or closes its branch. Both are remembered, and going to a page
   * unfolds the group and opens the branch it is in, or its own. Up and Down move over the shown
   * headings and items, Right opens one or moves into it, Left closes it or moves to the one it is
   * in, Home and End (lib/navTree.ts; roving focus). It is navigation, so everything is a plain
   * button in nested lists, a heading and the arrow say `aria-expanded`, not role=tree.
   * As icons only it shows every top page, no group folded; one with pages under it opens them as a menu.
   * What is off is not listed (lib/nav.ts sidebarGroups), but for the page on show and the two overlays, which say "off".
   * "Experimental" is in the tooltip and for screen readers only: a mark would cut the name at the
   * default width; the page itself says it. In a low window the rows are closer together.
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
  import Layers from '@lucide/svelte/icons/layers';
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
  import Compass from '@lucide/svelte/icons/compass';
  import Receipt from '@lucide/svelte/icons/receipt-text';
  import Timer from '@lucide/svelte/icons/timer';
  import MonitorSmartphone from '@lucide/svelte/icons/monitor-smartphone';
  import { DropdownMenu } from 'bits-ui';
  import { NAV_FOLDED_KEY, NAV_OPEN_KEY, findNav, flatItems, groupKey, groupOf, groupOfKey, sidebarGroups, parentOf, parseFoldedGroups, parseOpenBranches, shownItems, type GroupId, type NavGroup, type NavItem, type NavOff, type NavParts, type ScreenId } from '@/lib/nav';
  import { stepTree } from '@/lib/navTree';
  import { SIDEBAR_DEFAULT, SIDEBAR_KEY, SIDEBAR_MIN, clampWidth, keyWidth, maxWidthFor, parseSidebar } from '@/lib/sidebarWidth';
  import { cn } from '@/lib/utils';

  let {
    current = $bindable<ScreenId>('home'),
    version = '',
    dev = false,
    telemetry = null,
    parts = undefined,
    off = undefined,
    waiting = 0,
    scoped = false,
  }: {
    /** UI redesign mock: only the pages of the open page's group (the top bar picks the group). */
    scoped?: boolean; current: ScreenId; version?: string; dev?: boolean; /** Live telemetry is on (Live and Overlays & screens show), off or not known yet (neither). */ telemetry?: boolean | null; /** What depends on a plugin or the build (lib/nav.ts). */ parts?: NavParts; /** Pages of things that are off, or not read yet. */ off?: NavOff; /** Drafts of the player's assistant that wait on the Cockpits page. */ waiting?: number } = $props();
  const mark = (id: ScreenId) => (id === 'tele-screens' && waiting ? `${waiting} ${waiting === 1 ? 'draft waits' : 'drafts wait'}` : null);

  const icons = { home: House, enhancements: Sparkles, strings: Table2, patches: Wrench, blueprints: BookOpenCheck, ships: Rocket, shops: Store, commodities: Boxes, mining: Gem, loot: PackageOpen, wikelo: Gift, timers: Timer, nav: Compass, trades: Receipt, telemetry: Gauge, 'tele-missions': ClipboardList, 'tele-sharing': Share2, 'share-bridge': AppWindow, 'share-relay': Radio, 'share-lan': Smartphone, 'share-overlay': Cast, 'game-overlay': Layers, 'tele-screens': MonitorSmartphone, 'tele-view': MonitorSmartphone, 'tele-designer': PencilRuler, devices: Lightbulb, joysticks: Joystick, backups: Archive, activity: ScrollText, settings: Settings, explorer: Binary, datasets: Sheet, diff: GitCompare, files: FolderTree } as const;
  const ALL = $derived(sidebarGroups(dev, telemetry, parts, off, current));
  const NAV = $derived(scoped ? ALL.filter((g) => g.items.some((i) => i.id === current || i.children?.some((c) => c.id === current))) : ALL);
  const NAV_ITEMS = $derived(flatItems(NAV));

  function load(key: string): string | null {
    try {
      return localStorage.getItem(key);
    } catch {
      return null;
    }
  }
  function save(key: string, ids: readonly string[]) {
    try {
      localStorage.setItem(key, JSON.stringify(ids));
    } catch {
      /* storage blocked: remembered while the app runs */
    }
  }
  let open = $state<ScreenId[]>(parseOpenBranches(load(NAV_OPEN_KEY)));
  let foldedSaved = $state<GroupId[]>(parseFoldedGroups(load(NAV_FOLDED_KEY)));
  /** With one group shown, it is never folded. */
  const folded = $derived<GroupId[]>(scoped ? [] : foldedSaved);
  function setOpen(id: ScreenId, on: boolean) {
    if (on === open.includes(id)) return;
    open = on ? [...open, id] : open.filter((x) => x !== id);
    save(NAV_OPEN_KEY, open);
  }
  function setFolded(id: GroupId, on: boolean) {
    if (on === foldedSaved.includes(id)) return;
    foldedSaved = on ? [...foldedSaved, id] : foldedSaved.filter((x) => x !== id);
    save(NAV_FOLDED_KEY, foldedSaved);
  }
  /** The branch a page is in, or its own. */
  function branchOf(id: ScreenId): ScreenId | null {
    return parentOf(id) ?? (findNav(id).children?.length ? id : null);
  }
  /** Going to a page unfolds the group it is in, and opens its branch or its own. */
  function reveal(id: ScreenId) {
    const g = groupOf(id);
    if (g) setFolded(g, false);
    const p = branchOf(id);
    if (p) setOpen(p, true);
  }
  // Before the first paint for the page the app opens with, so nothing moves after it.
  // svelte-ignore state_referenced_locally
  let last = current;
  // svelte-ignore state_referenced_locally
  reveal(current);
  $effect.pre(() => {
    const now = current;
    if (now === last) return;
    last = now;
    reveal(now);
  });
  const saved = parseSidebar(load(SIDEBAR_KEY));
  /** The player's width; the window may show less of it (`shownWidth`). */
  let width = $state(saved.w);
  let collapsed = $state(saved.collapsed);
  $effect(() => {
    try {
      localStorage.setItem(SIDEBAR_KEY, JSON.stringify({ w: width, collapsed }));
    } catch {
      /* fine */
    }
  });

  /** Below this window width (CSS px, so it follows Interface size) the sidebar is a rail. */
  const NARROW = 768;
  let vw = $state(typeof window === 'undefined' ? 1200 : window.innerWidth);
  const narrow = $derived(vw < NARROW);
  /** The saved width within what this window allows; the saved value itself stays. */
  const shownWidth = $derived(clampWidth(width, vw));
  const maxWidth = $derived(maxWidthFor(vw));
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
  // Scoped: the group's name is the bar above the list, not a heading the keys can reach.
  const shown = $derived(shownItems(NAV, open, rail, folded, !scoped));
  /** The one item Tab reaches: the open page, or the closed branch or folded group it is in. */
  const tabStop = $derived.by(() => {
    const g = groupOf(current);
    return [current, parentOf(current), g && groupKey(g)].find((k) => k !== null && shown.some((x) => x.key === k)) ?? shown[0]?.key;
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
    else {
      const on = 'expand' in step;
      const key = on ? step.expand : step.collapse;
      const g = groupOfKey(key);
      if (g) setFolded(g, !on);
      else setOpen(key as ScreenId, on);
    }
  }
  /** What is listed, as text: it changes when an entry comes or goes, not with every status read. */
  const listed = $derived(NAV_ITEMS.map((i) => i.id).join());
  // The open page's entry is in view, whatever opened the page, and also when entries come in above it.
  $effect(() => {
    const id = tabStop;
    void rail;
    void listed;
    if (id && current) nav?.querySelector(`[data-nav-item="${id}"]`)?.scrollIntoView({ block: 'nearest' });
  });
  function pick(id: ScreenId) {
    current = id;
    closePeek(false);
  }
  const ITEM = 'hover:bg-sidebar-accent focus-visible:ring-sidebar-foreground/70 cursor-pointer transition-colors duration-[120ms] ease-[cubic-bezier(0.22,1,0.36,1)] motion-reduce:transition-none flex h-8 w-full min-w-0 items-center gap-2.5 rounded-md px-2 text-left outline-none focus-visible:ring-2 pointer-coarse:h-11 [@media(max-height:820px)_and_(pointer:fine)]:h-7';
  /** What a page is besides its name: "(experimental, off)". */
  const notes = (i: NavItem) => [i.badge?.toLowerCase(), i.off && 'off'].filter(Boolean).join(', ');
  const named = (i: NavItem) => (notes(i) ? `${i.label} (${notes(i)})` : i.label);

  /** Where a drag started: the pointer's x and the width then. */
  let drag0 = $state<{ id: number; x: number; w: number } | null>(null);
  function startDrag(e: PointerEvent) {
    if (e.button !== 0) return;
    e.preventDefault();
    drag0 = { id: e.pointerId, x: e.clientX, w: shownWidth };
    (e.currentTarget as HTMLElement).setPointerCapture(e.pointerId);
  }
  function drag(e: PointerEvent) {
    if (drag0?.id === e.pointerId) width = clampWidth(drag0.w + e.clientX - drag0.x, vw);
  }
  function endDrag(e: PointerEvent) {
    if (drag0?.id !== e.pointerId) return;
    drag0 = null;
    const el = e.currentTarget as HTMLElement;
    if (el.hasPointerCapture(e.pointerId)) el.releasePointerCapture(e.pointerId);
  }
  // The handle goes away mid-drag (collapsed, or the window went narrow) without its pointer
  // events: the drag ends with it, so the body's styles below are put back.
  $effect(() => {
    if (rail || narrow) drag0 = null;
  });
  // No text gets selected on the page while the handle is dragged, wherever the pointer goes.
  // The cleanup also runs when the sidebar unmounts.
  $effect(() => {
    if (!drag0) return;
    const body = document.body;
    const was = [body.style.userSelect, body.style.cursor];
    body.style.userSelect = 'none';
    body.style.cursor = 'col-resize';
    return () => {
      [body.style.userSelect, body.style.cursor] = was;
    };
  });
  function handleKey(e: KeyboardEvent) {
    const w = keyWidth(e.key, e.shiftKey, shownWidth, vw);
    if (w === null || e.altKey || e.ctrlKey || e.metaKey) return;
    e.preventDefault();
    width = w;
  }
</script>

{#snippet heading(group: NavGroup, id: GroupId)}
  {const key = $derived(groupKey(id))}
  {const shut = $derived(folded.includes(id))}
  {const waits = $derived(shut ? flatItems([group]).map((i) => mark(i.id)).find((m) => m) : null)}
  <button
    type="button"
    data-nav-item={key}
    tabindex={tabStop === key ? 0 : -1}
    class={cn('eyebrow hover:text-sidebar-foreground focus-visible:ring-sidebar-foreground/70 cursor-pointer transition-colors duration-[120ms] ease-[cubic-bezier(0.22,1,0.36,1)] motion-reduce:transition-none flex h-6 w-full min-w-0 items-center gap-1 rounded-md pr-1.5 pl-2 text-[10px] tracking-[0.03em] text-left outline-none focus-visible:ring-2 pointer-coarse:h-11', shut && groupOf(current) === id ? 'text-sidebar-primary' : 'text-muted-foreground')}
    aria-expanded={!shut}
    aria-controls="nav-group-{id}"
    onclick={() => setFolded(id, !shut)}
  >
    <span class="min-w-0 flex-1 truncate" title={group.label}>{group.label}</span>
    {#if waits}<span class="bg-primary size-1.5 shrink-0 rounded-full" title={waits} aria-hidden="true"></span><span class="sr-only">({waits})</span>{/if}
    <ChevronRight class={cn('size-3 shrink-0 transition-transform motion-reduce:transition-none', !shut && 'rotate-90')} aria-hidden="true" />
  </button>
{/snippet}

{#snippet link(item: NavItem, level: number)}
  {const Icon = $derived(icons[item.id])}
  {const active = $derived(current === item.id)}
  {const inside = $derived(!active && !open.includes(item.id) && parentOf(current) === item.id)}
  <button
    type="button"
    data-nav-item={item.id}
    tabindex={tabStop === item.id ? 0 : -1}
    class={cn(ITEM, 'aria-[current=page]:bg-sidebar-accent aria-[current=page]:text-sidebar-primary aria-[current=page]:font-medium', inside ? 'text-sidebar-primary' : item.off ? 'text-muted-foreground' : 'text-sidebar-foreground/85', rail && 'justify-center px-0', !rail && item.children?.length && 'gap-2 pr-1', level > 0 && 'gap-2 px-1.5 text-[12.5px]')}
    aria-current={active ? 'page' : undefined}
    aria-label={rail ? named(item) : undefined}
    title={rail ? (item.key ? `${item.label} (Alt+${item.key})` : item.off ? `${item.label} (off)` : item.label) : undefined}
    onclick={() => pick(item.id)}
  >
    {#if rail && item.off}
      <!-- As an icon it says "off" with a line through it (and in its name), not by colour alone. -->
      <span class="relative grid shrink-0 place-items-center" aria-hidden="true"><Icon class="size-4" /><span class="bg-sidebar absolute h-[3px] w-6 -rotate-45"></span><span class="absolute h-[1.5px] w-5.5 -rotate-45 bg-current"></span></span>
    {:else}
      <Icon class={cn('shrink-0', level ? 'size-3.5' : 'size-4')} aria-hidden="true" />
    {/if}
    {#if !rail}<span class="min-w-0 flex-1 truncate" title={named(item)}>{item.label}</span>{#if item.badge}<span class="sr-only">({item.badge.toLowerCase()})</span>{/if}{#if item.off}<span class="shrink-0 text-[11px]">off</span>{/if}{#if mark(item.id)}<span class="bg-primary size-1.5 shrink-0 rounded-full" title={mark(item.id)} aria-hidden="true"></span><span class="sr-only">({mark(item.id)})</span>{/if}{/if}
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
            class={cn('data-highlighted:bg-accent flex h-8 cursor-pointer items-center gap-2.5 rounded-md px-2 text-[13px] outline-none pointer-coarse:h-11', i === 0 ? 'font-medium' : 'pl-4', current === c.id && 'text-primary')}
            aria-current={current === c.id ? 'page' : undefined}
            onSelect={() => pick(c.id)}
          >
            <CIcon class="size-4 shrink-0" aria-hidden="true" />
            <span class="min-w-0 flex-1 truncate">{c.label}</span>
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
  style="width: {rail ? 52 : overlay ? Math.min(width, vw - 24) : shownWidth}px"
  aria-label="Main"
  onkeydown={(e) => {
    if (overlay && e.key === 'Escape') {
      e.preventDefault();
      closePeek(true);
    }
  }}
>
  <div class={cn('flex h-12 items-center gap-2 px-3', rail && 'justify-center px-0')}>
    <!-- Scoped: no title, the open top bar tab already names the section (a long one was cut here). -->
    {#if !rail}<span class="eyebrow text-primary flex-1 truncate">{scoped ? '' : 'StarOrg Codex'}</span>{/if}
    <Button bind:ref={toggleBtn} variant="ghost" size="icon-sm" aria-label={rail ? 'Expand sidebar' : 'Collapse sidebar'} aria-expanded={!rail} onclick={toggle}>
      {#if rail}<PanelLeftOpen aria-hidden="true" />{:else}<PanelLeftClose aria-hidden="true" />{/if}
    </Button>
  </div>
  <!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
  <nav bind:this={nav} class="flex min-h-0 flex-1 flex-col gap-2 overflow-y-auto [@media(max-height:820px)_and_(pointer:fine)]:gap-1 px-2 pb-3 [scrollbar-gutter:stable] [scrollbar-width:thin]" aria-label="Screens" onkeydown={onNavKey}>
    {#each NAV as group (group.id)}
      {const shut = $derived(!rail && group.id !== null && folded.includes(group.id))}
      <div class="flex flex-col gap-0.5">
        {#if scoped}
          <!-- The group's name is the bar above the list. -->
        {:else if group.id !== null && !rail}
          {@render heading(group, group.id)}
        {:else if group.label}
          <div class="bg-sidebar-border mx-2 my-1 h-px" aria-hidden="true"></div>
        {/if}
        <!-- The group's name for screen readers (in the rail its heading is a plain line). -->
        <ul id={group.id === null ? undefined : `nav-group-${group.id}`} class="flex flex-col gap-0.5 [@media(max-height:820px)_and_(pointer:fine)]:gap-0" aria-label={group.label ?? undefined} hidden={shut}>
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
                      class="text-muted-foreground hover:text-sidebar-foreground hover:bg-sidebar-accent focus-visible:ring-sidebar-foreground/70 cursor-pointer transition-colors duration-[120ms] ease-[cubic-bezier(0.22,1,0.36,1)] motion-reduce:transition-none grid size-6 shrink-0 place-items-center rounded-md outline-none focus-visible:ring-2 pointer-coarse:size-11"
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
  <div class={cn('border-sidebar-border flex items-center gap-2.5 border-t px-3 py-3', rail && 'flex-col justify-center gap-2 px-0')}>
    <img src="/logo.png" alt="" class="size-7" width="28" height="28" />
    {#if !rail}
      <div class="min-w-0 flex-1">
        <div class="truncate text-[12px] font-semibold">StarOrg Codex</div>
        <div class="text-muted-foreground mono text-[11px]">{version ? `v${version}` : ''}</div>
      </div>
    {/if}
    <!-- Settings from any section that has a sidebar; current (and lit) while Settings is open. -->
    <Button
      variant="ghost"
      size="icon-sm"
      class="aria-[current=page]:bg-sidebar-accent aria-[current=page]:text-sidebar-primary shrink-0 pointer-coarse:size-11"
      aria-label="Settings"
      title="Settings"
      aria-current={current === 'settings' ? 'page' : undefined}
      onclick={() => pick('settings')}
    >
      <Settings aria-hidden="true" />
    </Button>
  </div>
  {#if !rail && !narrow}
    <!-- A focusable separator is a widget (WAI-ARIA window splitter); Svelte does not know it. -->
    <!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions -->
    <div
      role="separator"
      aria-orientation="vertical"
      aria-label="Resize sidebar"
      aria-valuemin={SIDEBAR_MIN}
      aria-valuemax={maxWidth}
      aria-valuenow={shownWidth}
      aria-valuetext="{shownWidth} pixels wide"
      title="Drag to resize, double-click for the default width"
      tabindex="0"
      class={cn('hover:bg-primary/40 focus-visible:bg-primary/60 focus-visible:ring-sidebar-foreground/70 absolute top-0 -right-[3px] z-10 h-full w-[6px] cursor-col-resize touch-none outline-none select-none transition-colors duration-[120ms] focus-visible:ring-2 motion-reduce:transition-none pointer-coarse:-right-[8px] pointer-coarse:w-4', drag0 && 'bg-primary/60')}
      onpointerdown={startDrag}
      onpointermove={drag}
      onpointerup={endDrag}
      onpointercancel={endDrag}
      onlostpointercapture={() => (drag0 = null)}
      ondblclick={() => (width = SIDEBAR_DEFAULT)}
      onkeydown={handleKey}
    ></div>
  {/if}
</aside>

<span class="sr-only" aria-live="polite">{NAV_ITEMS.find((i) => i.id === current)?.label}</span>
