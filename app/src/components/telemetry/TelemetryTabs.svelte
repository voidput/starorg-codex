<script lang="ts">
  /**
   * The Live telemetry tab list (WAI-ARIA tabs, manual focus = selection): Now, Actions,
   * Missions, Events, Stats, Recordings. Left/Right/Home/End move and select; each tab carries
   * its badge from [`tabBadges`] (a count, and a dot when something new or alerting happened
   * there since you last looked). The dot's meaning is in the tab's accessible description, so
   * colour is never the only signal.
   */
  import Gauge from '@lucide/svelte/icons/gauge';
  import ListChecks from '@lucide/svelte/icons/list-checks';
  import ClipboardList from '@lucide/svelte/icons/clipboard-list';
  import ScrollText from '@lucide/svelte/icons/scroll-text';
  import ChartColumn from '@lucide/svelte/icons/chart-column';
  import Disc from '@lucide/svelte/icons/disc';
  import { TELEMETRY_TABS, stepTab, type TabBadge, type TelemetryTab } from '@/lib/telemetry';
  import { cn } from '@/lib/utils';

  let {
    tab,
    badges,
    idBase,
    onselect,
  }: {
    tab: TelemetryTab;
    badges: Record<TelemetryTab, TabBadge>;
    /** Tab ids are `${idBase}-tab-<id>`, the panel `${idBase}-panel`. */
    idBase: string;
    onselect: (t: TelemetryTab) => void;
  } = $props();

  const icons = { now: Gauge, actions: ListChecks, missions: ClipboardList, events: ScrollText, stats: ChartColumn, recordings: Disc } as const;
  const dotCls = { success: 'bg-success', warning: 'bg-warning', info: 'bg-primary', muted: 'bg-muted-foreground', destructive: 'bg-destructive' } as const;

  let list = $state<HTMLDivElement | null>(null);

  function go(t: TelemetryTab) {
    onselect(t);
    // Focus follows the selection (the button exists already: all six are always rendered).
    list?.querySelector<HTMLButtonElement>(`#${CSS.escape(`${idBase}-tab-${t}`)}`)?.focus();
  }

  function keydown(e: KeyboardEvent) {
    let next: TelemetryTab | null = null;
    if (e.key === 'ArrowRight') next = stepTab(tab, 1);
    else if (e.key === 'ArrowLeft') next = stepTab(tab, -1);
    else if (e.key === 'Home') next = TELEMETRY_TABS[0]!.id;
    else if (e.key === 'End') next = TELEMETRY_TABS[TELEMETRY_TABS.length - 1]!.id;
    if (!next) return;
    e.preventDefault();
    go(next);
  }
</script>

<!-- svelte-ignore a11y_interactive_supports_focus -->
<div bind:this={list} role="tablist" aria-label="Live telemetry sections" tabindex="-1" class="tele-tabs -mx-1 flex gap-0.5 overflow-x-auto border-b px-1" onkeydown={keydown}>
  {#each TELEMETRY_TABS as t (t.id)}
    {@const Icon = icons[t.id]}
    {@const b = badges[t.id]}
    {@const on = tab === t.id}
    <button
      type="button"
      role="tab"
      id="{idBase}-tab-{t.id}"
      aria-selected={on}
      aria-controls="{idBase}-panel"
      tabindex={on ? 0 : -1}
      title={b.hint ? `${t.hint}. ${b.hint}.` : t.hint}
      class={cn(
        'tele-tab relative flex shrink-0 items-center gap-1.5 rounded-t-md px-3 pt-2 pb-2.5 text-[13px] font-semibold whitespace-nowrap outline-none',
        'focus-visible:ring-ring/60 focus-visible:ring-2 focus-visible:ring-inset',
        on ? 'text-foreground after:bg-primary after:absolute after:inset-x-2 after:-bottom-px after:h-0.5 after:rounded-full' : 'text-muted-foreground hover:text-foreground hover:bg-accent/40',
      )}
      onclick={() => go(t.id)}
    >
      <Icon class={cn('size-4', on && 'text-primary')} aria-hidden="true" />
      {t.label}
      {#if b.count}
        <span class={cn('mono rounded-full px-1.5 text-[11px] leading-[18px] font-semibold', b.hot ? 'bg-primary/20 text-primary' : 'bg-secondary text-muted-foreground')}>{b.count}</span>
      {/if}
      {#if t.id === 'stats'}<span class="tele-tab-extra text-muted-foreground text-[11px] font-normal">mission and shard history</span>{/if}
      {#if b.dot}
        <span class={cn('size-[7px] rounded-full', dotCls[b.dot])} aria-hidden="true"></span>
        <span class="sr-only">{b.hint}</span>
      {/if}
    </button>
  {/each}
</div>

<style>
  .tele-tabs {
    scrollbar-width: none;
  }
  /* The Stats tab's extra words only where there is room. */
  @container tele (max-width: 1000px) {
    .tele-tab-extra {
      display: none;
    }
  }
  /* Narrow: tighter tabs so all six fit without scrolling (they still scroll if not). */
  @container tele (max-width: 760px) {
    .tele-tab {
      padding-inline: 0.5rem;
    }
  }
</style>
