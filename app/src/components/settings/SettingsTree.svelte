<script lang="ts">
  /**
   * The Settings rail (docs/plans/specs/settings-tree.md): the categories as a tree
   * as disclosure navigation (not role=tree): every node is a plain button in the tab order, so
   * Tab reaches each category, its chevron and its sections, in browse mode too.
   * - A category button opens its page (`aria-current="page"`), with its live summary line.
   * - A chevron beside it (a tab stop of its own) shows or hides its sections (`aria-expanded`,
   *   `aria-controls`); the expanded set is remembered (`settingsNav.expanded`, localStorage), and opening a category
   *   expands it. Nothing collapses by itself, so the rail never jumps.
   * - A section button opens its page and scrolls to it; the section in view is marked
   *   `aria-current="location"` (`settingsNav.section`, scroll-spy in SettingsScreen).
   * - Add-ons > Plugins is a branch: a node per plugin, in the list's two groups (a small heading
   *   each when both have plugins; not a stop for the keys), each under the one it needs (the
   *   host's own `requires`), with a mark for on, off or needs attention. A plugin's node opens
   *   its own page (`settingsNav.plugin`).
   * Extra keys (`stepTree`), on top of Tab: Up/Down move, Right expands or enters, Left collapses
   * or goes to the category, Home/End, Enter/Space open.
   * Narrow (under 640 px of the settings area): the categories as a row of chips, and under it
   * a second row with the open category's sections (for Add-ons a third, the plugins).
   */
  import ChevronRight from '@lucide/svelte/icons/chevron-right';
  import Gamepad from '@lucide/svelte/icons/gamepad-2';
  import Palette from '@lucide/svelte/icons/palette';
  import Globe from '@lucide/svelte/icons/globe';
  import Database from '@lucide/svelte/icons/database';
  import Wrench from '@lucide/svelte/icons/wrench';
  import MonitorSmartphone from '@lucide/svelte/icons/monitor-smartphone';
  import Puzzle from '@lucide/svelte/icons/puzzle';
  import PluginMark from '@/components/settings/plugins/PluginMark.svelte';
  import { groupedTree, missingProvider, pluginGroups, pluginMark, type PluginNode } from '@/lib/plugins';
  import { stepTree } from '@/lib/navTree';
  import { PLUGINS_KEY, SETTINGS_CATEGORIES, parseTreeKey, pluginKey, stepCategory, treeKey, railChildren, visibleNodes, type SettingsCat, type TreeKey } from '@/lib/settings';
  import { settingsNav } from '@/lib/settingsNav.svelte';
  import { lan } from '@/lib/stores/lan.svelte';
  import { pluginPackages } from '@/lib/stores/pluginPackages.svelte';
  import { plugins } from '@/lib/stores/plugins.svelte';
  import { cn } from '@/lib/utils';

  let {
    summaries,
    searching,
    onpick,
    onsection,
    onplugin,
  }: { summaries: Record<SettingsCat, string>; searching: boolean; onpick: (c: SettingsCat) => void; onsection: (c: SettingsCat, child: string) => void; onplugin: (id: string) => void } = $props();

  const ICONS = { game: Gamepad, telemetry: MonitorSmartphone, look: Palette, online: Globe, addons: Puzzle, storage: Database, advanced: Wrench } as const;

  let listEl = $state<HTMLElement | null>(null);
  const current = $derived(SETTINGS_CATEGORIES.find((c) => c.id === settingsNav.cat) ?? SETTINGS_CATEGORIES[0]!);
  const currentChildren = $derived(railChildren(current.id, lan.available));
  lan.ensure();
  void plugins.ensure();

  /** The groups (StarOrg's own, then others'), each its own tree; `tree` is them in a row. */
  const groups = $derived(pluginGroups(plugins.rows));
  // The user's names for their private plugins, here and on the Add-ons pages.
  $effect(() => {
    void plugins.list;
    void pluginPackages.load();
  });
  const nameOf = (p: PluginNode['plugin']) => { const l = p.package ? pluginPackages.label(p.id) : null; return l ? `${p.name} (${l})` : p.name; };
  const tree = $derived(groupedTree(plugins.rows));
  /** The plugins in the tree's order, with how deep each sits (the narrow row). */
  const flat = $derived.by(() => {
    const out: { node: PluginNode; depth: number }[] = [];
    const add = (nodes: PluginNode[], depth: number) => nodes.forEach((node) => (out.push({ node, depth }), add(node.kids, depth + 1)));
    add(tree, 0);
    return out;
  });
  const shown = $derived(visibleNodes(settingsNav.expanded, lan.available, tree));

  function nodeEl(k: TreeKey): HTMLElement | null {
    return listEl?.querySelector<HTMLElement>(`[data-tree-node="${CSS.escape(k)}"]`) ?? null;
  }

  function keydown(e: KeyboardEvent) {
    const t = e.target as HTMLElement | null;
    const cur = t?.dataset.treeNode;
    if (!cur || e.altKey || e.ctrlKey || e.metaKey) return;
    // The narrow chip row runs left to right: Left/Right step like Up/Down there.
    const row = listEl ? getComputedStyle(listEl).display === 'flex' : false;
    if (row) {
      const c = parseTreeKey(cur)?.cat;
      const next = c ? stepCategory(c, e.key) : null;
      if (!next) return;
      e.preventDefault();
      nodeEl(next)?.focus();
      return;
    }
    const step = stepTree(shown, cur, e.key);
    if (!step) return;
    e.preventDefault();
    if ('focus' in step) nodeEl(step.focus)?.focus();
    else if ('expand' in step) settingsNav.setExpanded(step.expand, true);
    else settingsNav.setExpanded(step.collapse, false);
  }

  const NODE = 'focus-visible:ring-ring/60 w-full min-w-0 rounded-md px-2 py-1 text-left text-[12.5px] outline-none focus-visible:ring-2 pointer-coarse:min-h-11';
  const nodeCls = (here: boolean) => cn(NODE, here ? 'text-primary bg-accent/60 font-medium' : 'text-muted-foreground hover:text-foreground hover:bg-accent/45');
</script>

{#snippet chevron(key: TreeKey, name: string, open: boolean, controls: string, cls: string)}
  <button
    type="button"
    class={cn('text-muted-foreground hover:text-foreground hover:bg-accent/70 focus-visible:ring-ring/60 size-6 place-items-center rounded-md outline-none focus-visible:ring-2 pointer-coarse:size-11', cls)}
    aria-expanded={open}
    aria-controls={controls}
    aria-label="{open ? 'Hide' : 'Show'} what is under {name}"
    title={open ? 'Close' : 'Open'}
    onclick={() => settingsNav.toggle(key)}
  >
    <ChevronRight class={cn('size-3.5 transition-transform motion-reduce:transition-none', open && 'rotate-90')} aria-hidden="true" />
  </button>
{/snippet}

{#snippet pluginNodes(nodes: PluginNode[], id: string, label: string, open: boolean)}
  <ul {id} class="mt-px ml-2 grid gap-px border-l pl-2" hidden={!open} aria-label={label}>
    {#each nodes as n (n.plugin.id)}
      {@render pluginNode(n)}
    {/each}
  </ul>
{/snippet}

{#snippet pluginNode(n: PluginNode)}
  <li>
    <div class="flex items-center gap-0.5">
      <button
        type="button"
        data-tree-node={pluginKey(n.plugin.id)}
        aria-current={!searching && settingsNav.plugin === n.plugin.id ? 'page' : undefined}
        class={cn(nodeCls(!searching && settingsNav.plugin === n.plugin.id), 'flex items-center gap-1.5')}
        onclick={() => onplugin(n.plugin.id)}
      >
        <span class={cn('min-w-0 flex-1 truncate', (missingProvider(n.plugin, plugins.rows) || n.plugin.state.state === 'unavailable') && 'opacity-60')}>{nameOf(n.plugin)}</span>
        <PluginMark {...pluginMark(n.plugin, plugins.rows)} />
      </button>
      {#if n.kids.length}{@render chevron(pluginKey(n.plugin.id), n.plugin.name, settingsNav.isExpanded(pluginKey(n.plugin.id)), `tree-${n.plugin.id}`, 'grid shrink-0')}{/if}
    </div>
    {#if n.kids.length}{@render pluginNodes(n.kids, `tree-${n.plugin.id}`, `Plugins that need ${n.plugin.name}`, settingsNav.isExpanded(pluginKey(n.plugin.id)))}{/if}
  </li>
{/snippet}

<nav aria-label="Settings" class="grid gap-2">
  <!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
  <ul bind:this={listEl} class="flex gap-1 overflow-x-auto @min-[640px]/settings:grid @min-[640px]/settings:gap-0.5 @min-[640px]/settings:overflow-visible" onkeydown={keydown}>
    {#each SETTINGS_CATEGORIES as c (c.id)}
      {@const Icon = ICONS[c.id]}
      {@const on = !searching && settingsNav.cat === c.id}
      {@const page = on && !settingsNav.plugin}
      {@const open = settingsNav.isExpanded(c.id)}
      {@const kids = railChildren(c.id, lan.available)}
      <li class="relative shrink-0">
        <button
          type="button"
          data-cat={c.id}
          data-tree-node={c.id}
          aria-current={page ? 'page' : undefined}
          class={cn(
            'focus-visible:ring-ring/60 grid w-full grid-cols-[1.125rem_minmax(0,1fr)] items-start gap-x-2.5 rounded-lg px-2.5 py-2 text-left outline-none focus-visible:ring-2 @min-[640px]/settings:pr-8',
            on ? 'bg-accent text-primary shadow-[inset_3px_0_0_var(--primary)]' : 'hover:bg-accent/55 text-foreground/90',
          )}
          onclick={() => onpick(c.id)}
        >
          <Icon class="mt-0.5 size-4.5" aria-hidden="true" />
          <span class="text-[13px] font-semibold whitespace-nowrap">{c.name}</span>
          <span class={cn('col-start-2 hidden truncate text-[11.5px] @min-[640px]/settings:block', on ? 'text-foreground/75' : 'text-muted-foreground')}>
            {#if c.badge}<span class="text-warning font-medium">{c.badge}</span>{' · '}{/if}{summaries[c.id]}
          </span>
        </button>
        {#if kids.length}
          {@render chevron(c.id, c.name, open, `tree-${c.id}`, 'absolute top-1.5 right-1 hidden @min-[640px]/settings:grid')}
          <ul id="tree-{c.id}" class="mt-0.5 mb-1 ml-[1.15rem] hidden gap-px border-l pl-2 @min-[640px]/settings:grid" hidden={!open} aria-label="Sections of {c.name}">
            {#each kids as ch (ch.id)}
              {@const k = treeKey(c.id, ch.id)}
              {@const here = page && settingsNav.section === ch.id}
              {@const branch = k === PLUGINS_KEY && tree.length > 0}
              {@const bopen = branch && settingsNav.isExpanded(k)}
              <li>
                <div class="flex items-center gap-0.5">
                  <button
                    type="button"
                    data-tree-node={k}
                    data-node={k}
                    aria-current={here ? 'location' : undefined}
                    class={cn(nodeCls(here), 'truncate')}
                    onclick={() => onsection(c.id, ch.id)}
                  >
                    {ch.label}
                  </button>
                  {#if branch}{@render chevron(k, ch.label, bopen, 'tree-plugins', 'grid shrink-0')}{/if}
                </div>
                {#if branch}
                  <ul id="tree-plugins" class="mt-px ml-2 grid gap-px border-l pl-2" hidden={!bopen} aria-label="Plugins">
                    {#each groups as g (g.party)}
                      {#if groups.length > 1}<li class="text-muted-foreground px-2 pt-1 text-[10.5px] font-medium tracking-wide uppercase" aria-hidden="true">{g.title}</li>{/if}
                      {#each g.tree as n (n.plugin.id)}{@render pluginNode(n)}{/each}
                    {/each}
                  </ul>
                {/if}
              </li>
            {/each}
          </ul>
        {/if}
      </li>
    {/each}
  </ul>
  {#if !searching && currentChildren.length}
    <!-- Narrow: the open category's sections as a second row of chips. -->
    <ul class="flex gap-1 overflow-x-auto @min-[640px]/settings:hidden" aria-label="Sections of {current.name}">
      {#each currentChildren as ch (ch.id)}
        {@const here = !settingsNav.plugin && settingsNav.section === ch.id}
        <li class="shrink-0">
          <button
            type="button"
            data-node="{current.id}/{ch.id}"
            aria-current={here ? 'location' : undefined}
            class={cn('focus-visible:ring-ring/60 rounded-full border px-2.5 py-1 text-[12px] whitespace-nowrap outline-none focus-visible:ring-2', here ? 'border-primary/50 text-primary bg-accent/60' : 'text-muted-foreground hover:text-foreground')}
            onclick={() => onsection(current.id, ch.id)}
          >
            {ch.label}
          </button>
        </li>
      {/each}
    </ul>
    {#if current.id === 'addons' && flat.length}
      <!-- Narrow: the plugins as a third row, in the tree's order. -->
      <ul class="flex gap-1 overflow-x-auto @min-[640px]/settings:hidden" aria-label="Plugins">
        {#each flat as f (f.node.plugin.id)}
          {@const here = settingsNav.plugin === f.node.plugin.id}
          <li class="flex shrink-0 items-center gap-1">
            {#if f.depth}<ChevronRight class="text-muted-foreground size-3" aria-hidden="true" />{/if}
            <button
              type="button"
              aria-current={here ? 'page' : undefined}
              class={cn('focus-visible:ring-ring/60 inline-flex items-center gap-1.5 rounded-full border px-2.5 py-1 text-[12px] whitespace-nowrap outline-none focus-visible:ring-2 pointer-coarse:min-h-11', here ? 'border-primary/50 text-primary bg-accent/60' : 'text-muted-foreground hover:text-foreground', missingProvider(f.node.plugin, plugins.rows) && 'opacity-60')}
              onclick={() => onplugin(f.node.plugin.id)}
            >
              {nameOf(f.node.plugin)} <PluginMark {...pluginMark(f.node.plugin, plugins.rows)} />
            </button>
          </li>
        {/each}
      </ul>
    {/if}
  {/if}
</nav>
