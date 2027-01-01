<script lang="ts">
  /**
   * Settings (spec 9.4; docs/plans/specs/settings-tree.md), in categories picked from a
   * sticky tree on the left (SettingsTree.svelte), each with a live summary line and its
   * sections as children: Game (install, launch hooks, game data), Live telemetry
   * (experimental: connection, data and recording, alerts and sounds, bridge), Look and
   * window, Online and privacy (every download, StarOrg Tools), Add-ons (packs), Storage and help (storage,
   * diagnostics), Advanced (Developer mode, local MCP server, command line). "Find a setting"
   * (or "/") searches every setting and action (lib/settings.ts). Developer-only settings show
   * only with Developer mode on; each category says how many it hides. Other screens open a
   * card with `app.settingsSection` (e.g. 'network'): its category opens first. Wide windows add
   * an "Online right now" rail (not on Online and privacy or Live telemetry, which show it all).
   */
  import { onMount, untrack } from 'svelte';
  import Search from '@lucide/svelte/icons/search';
  import X from '@lucide/svelte/icons/x';
  import ToneBadge from '@/components/common/ToneBadge.svelte';
  import GameCategory from '@/components/settings/GameCategory.svelte';
  import LookCategory from '@/components/settings/LookCategory.svelte';
  import OnlineCategory from '@/components/settings/OnlineCategory.svelte';
  import StorageCard from '@/components/settings/StorageCard.svelte';
  import DoctorCard from '@/components/settings/DoctorCard.svelte';
  import AdvancedCategory from '@/components/settings/AdvancedCategory.svelte';
  import AddonsCategory from '@/components/settings/AddonsCategory.svelte';
  import { packs } from '@/lib/stores/packs.svelte';
  import TelemetryCategory from '@/components/settings/TelemetryCategory.svelte';
  import SettingsTree from '@/components/settings/SettingsTree.svelte';
  import HiddenDevNote from '@/components/settings/HiddenDevNote.svelte';
  import SettingsRail from '@/components/settings/SettingsRail.svelte';
  import SettingsSearchResults from '@/components/settings/SettingsSearchResults.svelte';
  import { api } from '@/lib/contract/client';
  import type { StorageStatus } from '@/lib/contract/types';
  import {
    SETTINGS_CATEGORIES,
    addonsSummary,
    advancedSummary,
    categoryOfSection,
    downloadRows,
    downloadsSummary,
    gameSummary,
    isFindKey,
    lookSummary,
    storageSummary,
    lanSummary,
    visibleChildren,
    type SettingsCat,
  } from '@/lib/settings';
  import { revealSetting, settingsNav } from '@/lib/settingsNav.svelte';
  import { pluginsSummary } from '@/lib/plugins';
  import { pluginPackages } from '@/lib/stores/pluginPackages.svelte';
  import { plugins } from '@/lib/stores/plugins.svelte';
  import { lan } from '@/lib/stores/lan.svelte';
  import { telemetry } from '@/lib/stores/telemetry.svelte';
  import { sizeText } from '@/lib/storage';
  import { app } from '@/lib/stores/app.svelte';
  import { updates } from '@/lib/stores/update.svelte';
  import { storeManaged } from '@/lib/update';
  import { normalizeUiScale } from '@/lib/uiscale';

  let storage = $state<StorageStatus | null>(null);
  let pageEl = $state<HTMLElement | null>(null);
  let findEl = $state<HTMLInputElement | null>(null);

  // The Live telemetry summary says so while LAN view listens.
  onMount(() => lan.watch());
  // The Add-ons line in the rail (packs installed); the Packs section keeps it fresh while open.
  onMount(() => void packs.load());
  onMount(() => {
    // The Live telemetry summary line (the page loads the rest itself).
    if (!telemetry.status) void telemetry.load();
    api
      .storageStatus()
      .then((s) => {
        if (!storage) storage = s;
      })
      .catch(() => {
        /* the Storage card reports read errors */
      });
  });

  // Another screen asked for a card (Privacy -> Network, Live telemetry -> Experimental): open its
  // category before App scrolls to it.
  $effect.pre(() => {
    const c = categoryOfSection(app.settingsSection);
    if (c) untrack(() => settingsNav.open(c));
  });

  const searching = $derived(settingsNav.query.trim() !== '');
  const current = $derived(SETTINGS_CATEGORIES.find((c) => c.id === settingsNav.cat) ?? SETTINGS_CATEGORIES[0]!);

  /** The user's label of its maker, for a plugin from a file: the name is the maker's own text. */
  const pluginMaker = $derived(settingsNav.plugin ? pluginPackages.label(settingsNav.plugin) : null);
  const pluginName = $derived(settingsNav.plugin && settingsNav.cat === 'addons' ? (plugins.rows.find((p) => p.id === settingsNav.plugin)?.name ?? 'Plugin') : null);

  const summaries = $derived.by((): Record<SettingsCat, string> => {
    const s = app.settings;
    return {
      game: gameSummary(app.channels),
      look: s ? lookSummary(s.appearance.theme, s.appearance.palette, normalizeUiScale(s.appearance.ui_scale)) : '',
      online: s ? downloadsSummary(downloadRows(s, { storeManaged: storeManaged(updates.status) })) : '',
      storage: storageSummary(storage?.total_bytes, sizeText),
      addons: addonsSummary(packs.status?.packs.length ?? 0, packs.status?.dev.length ?? 0, plugins.rows.length ? pluginsSummary(plugins.rows) : ''),
      advanced: advancedSummary(),
      telemetry: lanSummary(lan.status?.available ? lan.status.settings.enabled : null),
    };
  });

  function pick(c: SettingsCat) {
    settingsNav.open(c);
    document.getElementById('main')?.scrollTo({ top: 0 });
  }

  /** A section in the rail: its page, then the section scrolled to and flashed. */
  function pickSection(c: SettingsCat, child: string) {
    const ch = visibleChildren(c, true).find((x) => x.id === child);
    if (!ch) return;
    settingsNav.open(c);
    settingsNav.section = child;
    void revealSetting(c, ch.anchor);
  }

  /** A plugin in the rail: its own page. The focus stays in the rail. */
  function pickPlugin(id: string) {
    settingsNav.openPlugin(id);
    document.getElementById('main')?.scrollTo({ top: 0 });
  }

  // Scroll-spy: the section of the open page nearest the top of the view is the one marked in
  // the rail (the last one once the page is scrolled to its end).
  $effect(() => {
    const cat = settingsNav.cat;
    if (searching || settingsNav.plugin) return;
    const main = document.getElementById('main');
    if (!main) return;
    const kids = visibleChildren(cat, true);
    let raf = 0;
    const spy = () => {
      raf = 0;
      const top = main.getBoundingClientRect().top;
      const shown = kids.map((ch) => ({ id: ch.id, el: document.getElementById(ch.anchor) })).filter((x): x is { id: string; el: HTMLElement } => !!x.el);
      if (!shown.length) return;
      let cur: string | null = null;
      const atEnd = main.scrollTop > 0 && main.scrollTop + main.clientHeight >= main.scrollHeight - 2;
      for (const x of shown) {
        const t = x.el.getBoundingClientRect().top - top;
        if (t <= 96 || (atEnd && t < main.clientHeight)) cur = x.id;
      }
      settingsNav.section = cur ?? (main.scrollTop <= 2 ? null : shown[0]!.id);
    };
    const onScroll = () => {
      if (!raf) raf = requestAnimationFrame(spy);
    };
    main.addEventListener('scroll', onScroll, { passive: true });
    // Measured again whenever the page grows or shrinks: a section that arrives after its data
    // is read (Add-ons > Plugins) moves the others without a scroll.
    const grown = pageEl && typeof ResizeObserver === 'function' ? new ResizeObserver(onScroll) : null;
    if (pageEl) grown?.observe(pageEl);
    onScroll();
    return () => {
      grown?.disconnect();
      main.removeEventListener('scroll', onScroll);
      if (raf) cancelAnimationFrame(raf);
    };
  });

  function clearFind(focus = true) {
    settingsNav.query = '';
    if (focus) findEl?.focus();
  }

  function onWindowKey(e: KeyboardEvent) {
    if (e.defaultPrevented || document.querySelector('[data-slot=dialog-content][data-state=open]')) return;
    const t = e.target as HTMLElement | null;
    if (isFindKey(e, t?.tagName ?? null, !!t?.isContentEditable)) {
      e.preventDefault();
      findEl?.focus();
    }
  }
  /** The list's column: as tall as the page's scroll area at most, so a long list scrolls on its own. */
  let treeCol = $state<HTMLDivElement | null>(null);
  $effect(() => {
    const col = treeCol;
    const main = document.getElementById('main');
    if (!col || !main || typeof ResizeObserver === 'undefined') return;
    const fit = () => col.style.setProperty('--settings-tree-h', `${main.clientHeight}px`);
    fit();
    const ro = new ResizeObserver(fit);
    ro.observe(main);
    return () => ro.disconnect();
  });
</script>

<svelte:window onkeydown={onWindowKey} />

{#if app.settings}
  <div class="@container/settings">
    <div class="grid items-start gap-5 @min-[640px]/settings:grid-cols-[12.5rem_minmax(0,1fr)] @min-[1000px]/settings:grid-cols-[14rem_minmax(0,1fr)] @min-[1000px]/settings:gap-7">
      <!-- The list keeps its place and scrolls by itself: the settings on the right never move it. -->
      <div
        bind:this={treeCol}
        class="bg-background/95 z-10 grid content-start gap-3 @min-[640px]/settings:sticky @min-[640px]/settings:top-0 @min-[640px]/settings:-mt-1 @min-[640px]/settings:max-h-[calc(var(--settings-tree-h,100dvh)-2.5rem)] @min-[640px]/settings:grid-rows-[auto_minmax(0,1fr)] @min-[640px]/settings:pt-1"
      >
        <label class="bg-card border-input min-w-0 focus-within:border-primary focus-within:ring-primary/20 flex h-9 items-center gap-2 rounded-lg border px-2.5 focus-within:ring-3">
          <Search class="text-muted-foreground size-4 shrink-0" aria-hidden="true" />
          <input
            bind:this={findEl}
            type="search"
            class="placeholder:text-muted-foreground w-0 min-w-0 flex-1 bg-transparent text-[13px] outline-none [&::-webkit-search-cancel-button]:hidden"
            placeholder="Find a setting"
            aria-label="Find a setting"
            aria-keyshortcuts="/"
            autocomplete="off"
            spellcheck={false}
            bind:value={settingsNav.query}
            onkeydown={(e) => {
              if (e.key === 'Escape' && settingsNav.query) {
                e.preventDefault();
                e.stopPropagation();
                clearFind();
              }
            }}
          />
          {#if searching}
            <button type="button" class="text-muted-foreground hover:text-foreground focus-visible:ring-ring/60 rounded-sm outline-none focus-visible:ring-2" aria-label="Clear search" onclick={() => clearFind()}><X class="size-3.5" aria-hidden="true" /></button>
          {:else}
            <kbd class="text-muted-foreground border-input bg-secondary rounded border px-1.5 font-mono text-[11px]" aria-hidden="true">/</kbd>
          {/if}
        </label>

        <div class="grid min-h-0 content-start gap-3 @min-[640px]/settings:overflow-y-auto @min-[640px]/settings:overscroll-contain @min-[640px]/settings:pr-1">
          <SettingsTree {summaries} {searching} onpick={pick} onsection={pickSection} onplugin={pickPlugin} />
          <p class="text-muted-foreground hidden px-1 text-[11.5px] @min-[640px]/settings:block">Changes save as you make them.</p>
        </div>
      </div>

      <div class="@container/content min-w-0">
        <div class="grid items-start gap-6 @min-[1060px]/content:grid-cols-[minmax(0,48rem)_17rem]">
          <div class="grid min-w-0 gap-4" bind:this={pageEl}>
            {#if searching}
              <SettingsSearchResults query={settingsNav.query} onclear={() => clearFind()} />
            {:else}
              <div class="grid gap-0.5">
                {#if pluginName}
                  <nav aria-label="Where this is"><button type="button" class="text-primary focus-visible:ring-ring/60 rounded-sm text-[12px] outline-none hover:underline focus-visible:ring-2 pointer-coarse:min-h-11" onclick={() => pickSection('addons', 'plugins')}>Add-ons > Plugins</button></nav>
                  <h2 class="text-lg font-bold break-words">{pluginName}{#if pluginMaker}<span class="text-muted-foreground font-normal">{' '}({pluginMaker})</span>{/if}</h2>
                {:else}
                <h2 class="flex flex-wrap items-center gap-2 text-lg font-bold">{current.name}{#if current.badge}<ToneBadge tone="warning" label={current.badge} />{/if}</h2>
                <p class="text-muted-foreground">{current.desc}</p>
                {/if}
              </div>
              {#if current.id === 'game'}
                <GameCategory />
              {:else if current.id === 'telemetry'}
                <TelemetryCategory />
              {:else if current.id === 'look'}
                <LookCategory />
              {:else if current.id === 'online'}
                <OnlineCategory />
              {:else if current.id === 'addons'}
                <AddonsCategory />
              {:else if current.id === 'storage'}
                <StorageCard bind:s={storage} />
                <DoctorCard />
                <HiddenDevNote cat="storage" />
              {:else}
                <AdvancedCategory />
              {/if}
            {/if}
          </div>
          {#if !searching && current.id !== 'online' && current.id !== 'telemetry' && !pluginName}
            <div class="sticky top-0 hidden @min-[1060px]/content:block">
              <SettingsRail />
            </div>
          {/if}
        </div>
      </div>
    </div>
  </div>
{/if}

<style>
  /* A setting picked from "Find a setting" (or a jump from another screen) lights up briefly. */
  :global(.setting-flash) {
    border-radius: 0.5rem;
    animation: setting-flash 1.6s ease-out;
  }
  @keyframes -global-setting-flash {
    from {
      background: color-mix(in srgb, var(--primary) 22%, transparent);
      box-shadow: 0 0 0 6px color-mix(in srgb, var(--primary) 22%, transparent);
    }
    to {
      background: transparent;
      box-shadow: 0 0 0 6px transparent;
    }
  }
  @media (prefers-reduced-motion: reduce) {
    :global(.setting-flash) {
      animation: none;
      outline: 2px solid var(--primary);
      outline-offset: 4px;
    }
  }
</style>
