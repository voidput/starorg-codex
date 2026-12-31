<script lang="ts">
  /**
   * Ctrl/Cmd+K command palette (spec 9.3): go to a screen, switch channel, apply, open setup (all of it or one part),
   * make the interface larger or smaller (Settings → Appearance → Interface size).
   * Apply is listed only when writing is allowed (not while the game runs or a job runs).
   * With Developer mode on (addendum 7.8): "Find record…" searches the explorer for the typed
   * text, "Open record by GUID" opens a pasted GUID. Any typed text also offers "Where to buy …":
   * the Shops screen's item search with that text.
   * From two characters on it also finds ships, missions, blueprints and items (`palette_search`,
   * cached data only: typing never reads Data.p4k) and settings rows, in groups of a few. A pick
   * opens its screen with it selected (`app.openPick`). What was not read yet is said in a row
   * that fixes it.
   */
  import { tick, untrack } from 'svelte';
  import * as Dialog from '@/components/ui/dialog';
  import { Input } from '@/components/ui/input';
  import { flatItems, fullLabel, navGroups, type ScreenId } from '@/lib/nav';
  import { app } from '@/lib/stores/app.svelte';
  import { dev } from '@/lib/stores/dev.svelte';
  import { telemetry } from '@/lib/stores/telemetry.svelte';
  import { isGuidLike } from '@/lib/devnav';
  import { whereToBuyLabel } from '@/lib/shops';
  import { shopsState } from '@/lib/stores/shops.svelte';
  import { cn } from '@/lib/utils';
  import { share } from '@/lib/stores/shareState.svelte';
  import { pluginPackages } from '@/lib/stores/pluginPackages.svelte';
  import { plugins } from '@/lib/stores/plugins.svelte';
  import { JOYSTICKS_PLUGIN, NAV_PLUGIN, TELEMETRY_PLUGIN, TRADE_LOG_PLUGIN, VIRPIL_PLUGIN } from '@/lib/plugins';
  import { zoomTarget } from '@/lib/uiscale';
  import { api, toContractError } from '@/lib/contract/client';
  import type { PaletteSearch } from '@/lib/contract/types';
  import { int } from '@/lib/format';
  import { guard } from '@/lib/loadstate';
  import { GROUP_LABEL, MIN_QUERY, PER_GROUP, SEARCH_WAIT, SETUP_COMMANDS, step, stillMatches, unread, type Unread } from '@/lib/palette';
  import { SETTINGS_CATEGORIES, searchSettings } from '@/lib/settings';
  import { gameOverlay } from '@/lib/stores/gameOverlay.svelte';
  import { lan } from '@/lib/stores/lan.svelte';
  import { overlay } from '@/lib/stores/overlay.svelte';
  import type { OnlyId } from '@/components/wizard/features';
  import { relay } from '@/lib/stores/relay.svelte';
  import { toast } from '@/lib/stores/toast.svelte';

  let { open = $bindable(false), go }: { open: boolean; go: (s: ScreenId) => void } = $props();
  let q = $state('');
  let sel = $state(0);

  interface Cmd {
    id: string;
    label: string;
    hint: string;
    run: () => void;
  }
  const devOn = $derived(!!app.settings?.advanced.developer_mode);
  // The typed text is captured now: running a command clears the input first.
  const devCmds = $derived.by<Cmd[]>(() => {
    const typed = q.trim();
    return devOn
      ? [
          { id: 'dev-find', label: typed ? `Find record “${typed}”` : 'Find record…', hint: 'Explorer', run: () => dev.findRecord(typed, () => go('explorer')) },
          ...(isGuidLike(typed) ? [{ id: 'dev-guid', label: `Open record ${typed}`, hint: 'Explorer', run: () => dev.openRecord(typed, () => go('explorer')) }] : [{ id: 'dev-guid', label: 'Open record by GUID', hint: 'Paste a GUID', run: () => dev.findRecord('', () => go('explorer')) }]),
        ]
      : [];
  });
  // Like the dev commands, it takes the typed text (captured now) and always shows with some.
  const shopCmds = $derived.by<Cmd[]>(() => {
    const typed = q.trim();
    const label = whereToBuyLabel(typed);
    return label ? [{ id: 'shop-item', label, hint: 'Shops', run: () => shopsState.findItem(typed, () => go('shops')) }] : [];
  });
  /** Setup can open for it: this build has it. */
  function canSetUp(only: OnlyId | null): boolean {
    if (!only || only === 'strings' || only === 'startup') return true;
    if (!telemetry.status || plugins.phase(TELEMETRY_PLUGIN) === 'unavailable') return false;
    if (only === 'gameOverlay') return !!gameOverlay.status;
    return only === 'streamOverlay' ? overlay.available : only === 'phone' ? lan.available : true;
  }
  const cmds = $derived<Cmd[]>([
    // Hint: the shortcut, else the badge, else the sidebar group (only Dev screens read "Developer").
    ...navGroups(devOn, telemetry.status ? telemetry.enabled : null, { devices: plugins.phase(VIRPIL_PLUGIN) === 'on', joysticks: plugins.phase(JOYSTICKS_PLUGIN) === 'on', nav: plugins.phase(NAV_PLUGIN) === 'on', trades: plugins.phase(TRADE_LOG_PLUGIN) === 'on', without: share.without }).flatMap((g) =>
      // A page under another carries that one's name ("Sharing: Team relay").
      flatItems([g]).map((n) => ({ id: `go-${n.id}`, label: `Go to ${fullLabel(n)}`, hint: n.key ? `Alt+${n.key}` : (n.badge ?? (g.label === 'Dev' ? 'Developer' : (g.label ?? 'Screen'))), run: () => go(n.id) })),
    ),
    ...app.channels.map((c) => ({ id: `ch-${c.channel}`, label: `Switch to ${c.channel}`, hint: 'Channel', run: () => app.selectChannel(c.channel) })),
    ...(app.channel?.set_up && !app.blocked ? [{ id: 'apply', label: `Apply to ${app.channel.channel}`, hint: 'Action', run: () => app.requestApply() }] : []),
    // While the game runs: the header's "Apply when game closes" toggle.
    ...(app.channel?.set_up && (app.channel.game_running || app.queued) && !app.busy
      ? [{ id: 'apply-queue', label: app.queued ? `Cancel apply when ${app.channel.channel} closes` : `Apply to ${app.channel.channel} when the game closes`, hint: 'Action', run: () => app.toggleQueue() }]
      : []),
    ...SETUP_COMMANDS.filter((c) => canSetUp(c.only)).map((c) => ({ id: c.id, label: c.label, hint: 'Setup', run: () => app.openWizard(c.only) })),
    ...(app.settings
      ? [
          { id: 'scale-up', label: 'Larger interface', hint: 'Ctrl+=', run: () => void app.setUiScale((cur) => zoomTarget(cur, 'in')) },
          { id: 'scale-down', label: 'Smaller interface', hint: 'Ctrl+-', run: () => void app.setUiScale((cur) => zoomTarget(cur, 'out')) },
          { id: 'scale-reset', label: 'Interface size 100%', hint: 'Ctrl+0', run: () => void app.setUiScale((cur) => zoomTarget(cur, 'reset')) },
        ]
      : []),
  ]);

  // What the backend finds: asked after a short pause, an older answer is dropped. Until the new
  // answer is here the last one's hits stay as long as they still match.
  let answer = $state.raw<PaletteSearch | null>(null);
  /** The channel `answer` is of: another channel's hits are not shown while the new ones load. */
  let answerOf = '';
  let failed = $state<string | null>(null);
  let searching = $state(false);
  const seq = guard();
  const query = $derived(open && q.trim().length >= MIN_QUERY ? q.trim() : '');
  $effect(() => {
    const query_ = query;
    const channel = app.targetKey;
    void app.rev;
    const live = seq.next();
    if (channel !== answerOf) answer = null;
    if (!query_) {
      answer = null;
      failed = null;
      searching = false;
      return;
    }
    searching = true;
    const target = untrack(() => (app.target ? $state.snapshot(app.target) : null));
    const t = setTimeout(() => {
      api
        .paletteSearch({ target, query: query_, limit: PER_GROUP })
        .then((r) => {
          if (!live()) return;
          answer = r;
          answerOf = channel;
          failed = null;
        })
        .catch((e) => {
          if (!live()) return;
          answer = null;
          failed = toContractError(e).message;
        })
        .finally(() => {
          if (live()) searching = false;
        });
    }, SEARCH_WAIT);
    return () => clearTimeout(t);
  });
  $effect(() => {
    if (open) lan.ensure();
  });

  interface Group {
    id: string;
    label: string;
    /** Everything that matches, when more than the rows. */
    total: number;
    rows: Cmd[];
  }
  const settingHits = $derived(query ? searchSettings(query, devOn, relay.on, lan.available, pluginPackages.private).hits : []);
  function fix(u: Unread) {
    if (u.id === 'setup') app.setUpText();
    else if (u.id === 'shops') {
      app.settingsSection = 'network';
      go('settings');
    } else void readGameData();
  }
  async function readGameData() {
    if (!app.target) return;
    try {
      await api.readGameData($state.snapshot(app.target));
      await app.refresh();
    } catch (e) {
      toast('error', 'Could not read the game data', toContractError(e).message);
    }
  }
  const groups = $derived.by<Group[]>(() => {
    const words = q.trim().toLowerCase();
    const list = (id: string, label: string, rows: Cmd[], total = rows.length): Group => ({ id, label, rows, total });
    return [
      list('commands', 'Commands', cmds.filter((c) => c.label.toLowerCase().includes(words))),
      ...(query ? (answer?.groups ?? []) : []).map((g) => {
        const hits = searching ? g.hits.filter((h) => stillMatches(h, query)) : g.hits;
        return list(
          g.kind,
          GROUP_LABEL[g.kind],
          hits.map((h) => {
            const { target } = h;
            return {
              id: `${g.kind}-${JSON.stringify(target)}`,
              label: h.name,
              hint: h.detail,
              run: () => (target.to === 'record' ? dev.openRecord(target.name, () => go('explorer')) : app.openPick(target)),
            };
          }),
          searching ? hits.length : g.total,
        );
      }),
      list(
        'settings',
        'Settings',
        settingHits.slice(0, PER_GROUP).map((e) => ({
          id: `set-${e.id}`,
          label: e.label,
          hint: SETTINGS_CATEGORIES.find((c) => c.id === e.cat)?.name ?? 'Settings',
          run: () => {
            if (e.page) return go(e.page);
            app.settingsSection = e.anchor;
            go('settings');
          },
        })),
        settingHits.length,
      ),
      // These take the typed text as their argument, so they always show with some.
      list('text', words ? 'Look for this text' : 'Developer', [...shopCmds, ...devCmds]),
      list('unread', 'Not searched', query && answer ? unread(answer, app.channel?.channel ?? 'this channel').map((u) => ({ id: `fix-${u.id}`, label: u.text, hint: u.action, run: () => fix(u) })) : []),
    ].filter((g) => g.rows.length);
  });
  const shown = $derived(groups.flatMap((g) => g.rows));
  const at = $derived(Math.min(sel, shown.length - 1));
  // A row moved to stays the chosen one when more groups arrive above it, until the text changes.
  let kept: string | null = null;
  $effect(() => {
    void q;
    sel = 0;
    kept = null;
  });
  $effect(() => {
    const rows = shown;
    untrack(() => {
      const i = kept === null ? -1 : rows.findIndex((r) => r.id === kept);
      if (i >= 0) sel = i;
      else {
        kept = null;
        sel = 0;
      }
    });
  });
  function choose(i: number) {
    sel = i;
    kept = i > 0 ? (shown[i]?.id ?? null) : null;
  }

  function run(c: Cmd | undefined) {
    if (!c) return;
    open = false;
    q = '';
    kept = null;
    c.run();
  }
  function key(e: KeyboardEvent) {
    const next = step(at, shown.length, e.key);
    if (next !== null) {
      choose(next);
      void tick().then(() => document.getElementById(`pal-${next}`)?.scrollIntoView({ block: 'nearest' }));
    } else if (e.key === 'Enter' && !e.isComposing) run(shown[at]);
    else return;
    e.preventDefault();
  }
</script>

<Dialog.Root bind:open>
  <Dialog.Content class="top-[12%] translate-y-0 gap-2 p-2 sm:max-w-xl" showCloseButton={false}>
    <Dialog.Title class="sr-only">Command palette</Dialog.Title>
    <Input
      bind:value={q}
      placeholder="Find a screen, ship, item, mission, blueprint or setting"
      aria-label="Search or command"
      role="combobox"
      aria-expanded="true"
      aria-autocomplete="list"
      aria-controls="palette-list"
      aria-activedescendant={shown[at] ? `pal-${at}` : undefined}
      onkeydown={key}
    />
    <div id="palette-list" role="listbox" aria-label="Results" aria-busy={searching} class="max-h-[min(60dvh,30rem)] overflow-y-auto">
      {#each groups as g, gi (g.id)}
        {@const from = groups.slice(0, gi).reduce((n, x) => n + x.rows.length, 0)}
        <div role="group" aria-labelledby="pal-g-{g.id}">
          <div id="pal-g-{g.id}" class="text-muted-foreground flex items-baseline justify-between px-2 pt-2 pb-1 text-[11px] font-medium">
            <span>{g.label}</span>{#if g.total > g.rows.length}<span class="tabular-nums">{int(g.rows.length)} of {int(g.total)}</span>{/if}
          </div>
          {#each g.rows as c, k (c.id)}
            {@const i = from + k}
            <!-- svelte-ignore a11y_click_events_have_key_events -->
            <div
              id="pal-{i}"
              role="option"
              tabindex="-1"
              aria-selected={i === at}
              class={cn('flex min-h-8 cursor-pointer items-center justify-between gap-3 rounded-md px-2 py-1 pointer-coarse:min-h-11', i === at && 'bg-accent')}
              onpointermove={() => i !== at && choose(i)}
              onclick={() => run(c)}
            >
              <span class="min-w-0 truncate" title={c.label}>{c.label}</span><span class="text-muted-foreground max-w-[45%] shrink-0 truncate text-[11.5px]">{c.hint}</span>
            </div>
          {/each}
        </div>
      {/each}
      {#if !shown.length && !searching}<p class="text-muted-foreground m-0 px-2 py-4 text-center">Nothing matches.</p>{/if}
    </div>
    <p class="text-muted-foreground m-0 min-h-4 px-2 text-[11.5px]" role="status">
      {#if failed}{failed}{:else if searching}Searching…{:else if query}{int(shown.length)} {shown.length === 1 ? 'row' : 'rows'}{:else}Type two characters or more to search{app.channel ? ` ${app.channel.channel}` : ''}.{/if}
    </p>
  </Dialog.Content>
</Dialog.Root>
