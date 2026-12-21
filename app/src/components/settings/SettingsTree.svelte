<script lang="ts">
  /**
   * The Settings rail (docs/plans/specs/settings-tree.md): the six categories as a two-level tree
   * (disclosure navigation, not role=tree: every node is a plain button).
   * - A category button opens its page (`aria-current="page"`), with its live summary line.
   * - A chevron beside it shows or hides its sections (`aria-expanded`, `aria-controls`); the
   *   expanded set is remembered (`settingsNav.expanded`, localStorage), and opening a category
   *   expands it. Nothing collapses by itself, so the rail never jumps.
   * - A section button opens its page and scrolls to it; the section in view is marked
   *   `aria-current="location"` (`settingsNav.section`, scroll-spy in SettingsScreen).
   * Keys (`stepTree`): Up/Down move, Right expands or enters, Left collapses or goes to the
   * category, Home/End, Enter/Space open. One tab stop (roving tabindex).
   * Narrow (under 640 px of the settings area): the categories as a row of chips, and under it
   * a second row with the open category's sections.
   */
  import ChevronRight from '@lucide/svelte/icons/chevron-right';
  import Gamepad from '@lucide/svelte/icons/gamepad-2';
  import Gauge from '@lucide/svelte/icons/gauge';
  import Palette from '@lucide/svelte/icons/palette';
  import Globe from '@lucide/svelte/icons/globe';
  import Database from '@lucide/svelte/icons/database';
  import Wrench from '@lucide/svelte/icons/wrench';
  import { SETTINGS_CATEGORIES, parseTreeKey, stepCategory, stepTree, treeKey, visibleChildren, type SettingsCat, type TreeKey } from '@/lib/settings';
  import { settingsNav } from '@/lib/settingsNav.svelte';
  import { relay } from '@/lib/stores/relay.svelte';
  import { cn } from '@/lib/utils';

  let {
    summaries,
    searching,
    onpick,
    onsection,
  }: { summaries: Record<SettingsCat, string>; searching: boolean; onpick: (c: SettingsCat) => void; onsection: (c: SettingsCat, child: string) => void } = $props();

  const ICONS = { game: Gamepad, telemetry: Gauge, look: Palette, online: Globe, storage: Database, advanced: Wrench } as const;

  let listEl = $state<HTMLElement | null>(null);
  /** The node that holds the tab stop: the last one focused, else the open category. */
  let focusKey = $state<TreeKey | null>(null);
  const relayOn = $derived(relay.available);
  const tabStop = $derived.by(() => {
    const k = focusKey ? parseTreeKey(focusKey) : null;
    if (k && (!k.child || settingsNav.isExpanded(k.cat))) return focusKey;
    return settingsNav.cat as TreeKey;
  });
  const current = $derived(SETTINGS_CATEGORIES.find((c) => c.id === settingsNav.cat) ?? SETTINGS_CATEGORIES[0]!);
  const currentChildren = $derived(visibleChildren(current.id, relayOn));

  function nodeEl(k: TreeKey): HTMLElement | null {
    return listEl?.querySelector<HTMLElement>(`[data-tree-node="${k}"]`) ?? null;
  }

  /** The nodes shown right now, top to bottom (hidden ones, e.g. sections in the narrow row, left out). */
  function shownNodes(): TreeKey[] {
    return [...(listEl?.querySelectorAll<HTMLElement>('[data-tree-node]') ?? [])].filter((n) => n.offsetParent !== null).map((n) => n.dataset.treeNode!);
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
      focusKey = next;
      nodeEl(next)?.focus();
      return;
    }
    const step = stepTree(shownNodes(), cur, e.key);
    if (!step) return;
    e.preventDefault();
    if ('focus' in step) {
      focusKey = step.focus;
      nodeEl(step.focus)?.focus();
    } else if ('expand' in step) settingsNav.setExpanded(step.expand, true);
    else settingsNav.setExpanded(step.collapse, false);
  }
</script>

<nav aria-label="Settings" class="grid gap-2">
  <!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
  <ul bind:this={listEl} class="flex gap-1 overflow-x-auto @min-[640px]/settings:grid @min-[640px]/settings:gap-0.5 @min-[640px]/settings:overflow-visible" onkeydown={keydown}>
    {#each SETTINGS_CATEGORIES as c (c.id)}
      {@const Icon = ICONS[c.id]}
      {@const on = !searching && settingsNav.cat === c.id}
      {@const open = settingsNav.isExpanded(c.id)}
      {@const kids = visibleChildren(c.id, relayOn)}
      <li class="relative shrink-0">
        <button
          type="button"
          data-cat={c.id}
          data-tree-node={c.id}
          tabindex={tabStop === c.id ? 0 : -1}
          aria-current={on ? 'page' : undefined}
          class={cn(
            'focus-visible:ring-ring/60 grid w-full grid-cols-[1.125rem_minmax(0,1fr)] items-start gap-x-2.5 rounded-lg px-2.5 py-2 text-left outline-none focus-visible:ring-2 @min-[640px]/settings:pr-8',
            on ? 'bg-accent text-primary shadow-[inset_3px_0_0_var(--primary)]' : 'hover:bg-accent/55 text-foreground/90',
          )}
          onfocus={() => (focusKey = c.id)}
          onclick={() => onpick(c.id)}
        >
          <Icon class="mt-0.5 size-4.5" aria-hidden="true" />
          <span class="text-[13px] font-semibold whitespace-nowrap">{c.name}</span>
          <span class={cn('col-start-2 hidden truncate text-[11.5px] @min-[640px]/settings:block', on ? 'text-foreground/75' : 'text-muted-foreground')}>
            {#if c.badge}<span class="text-warning font-medium">{c.badge}</span>{' · '}{/if}{summaries[c.id]}
          </span>
        </button>
        {#if kids.length}
          <button
            type="button"
            tabindex={-1}
            class="text-muted-foreground hover:text-foreground hover:bg-accent/70 focus-visible:ring-ring/60 absolute top-1.5 right-1 hidden size-6 place-items-center rounded-md outline-none focus-visible:ring-2 @min-[640px]/settings:grid"
            aria-expanded={open}
            aria-controls="tree-{c.id}"
            aria-label="{open ? 'Hide' : 'Show'} sections of {c.name}"
            title="{open ? 'Hide' : 'Show'} sections"
            onclick={() => settingsNav.toggle(c.id)}
          >
            <ChevronRight class={cn('size-3.5 transition-transform motion-reduce:transition-none', open && 'rotate-90')} aria-hidden="true" />
          </button>
          <ul id="tree-{c.id}" class="mt-0.5 mb-1 ml-[1.15rem] hidden gap-px border-l pl-2 @min-[640px]/settings:grid" hidden={!open} aria-label="Sections of {c.name}">
            {#each kids as ch (ch.id)}
              {@const k = treeKey(c.id, ch.id)}
              {@const here = on && settingsNav.section === ch.id}
              <li>
                <button
                  type="button"
                  data-tree-node={k}
                  data-node={k}
                  tabindex={tabStop === k ? 0 : -1}
                  aria-current={here ? 'location' : undefined}
                  class={cn(
                    'focus-visible:ring-ring/60 w-full truncate rounded-md px-2 py-1 text-left text-[12.5px] outline-none focus-visible:ring-2',
                    here ? 'text-primary bg-accent/60 font-medium' : 'text-muted-foreground hover:text-foreground hover:bg-accent/45',
                  )}
                  onfocus={() => (focusKey = k)}
                  onclick={() => onsection(c.id, ch.id)}
                >
                  {ch.label}
                </button>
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
        {@const here = settingsNav.section === ch.id}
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
  {/if}
</nav>
