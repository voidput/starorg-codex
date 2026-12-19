<script lang="ts">
  /**
   * Settings (spec 9.4), in five categories picked from a sticky list on the left, each with a
   * live summary line: Game (install, channels, launch hooks, game data), Look and window,
   * Online and privacy (every download, StarOrg Tools), Storage and help (storage, diagnostics),
   * Advanced (Developer mode, Experimental, command line). "Find a setting" (or "/") searches
   * every setting and action (lib/settings.ts). Developer-only settings show only with
   * Developer mode on; each category says how many it hides. Other screens open a card with
   * `app.settingsSection` (e.g. 'network'): its category opens first. Wide windows add an
   * "Online right now" rail.
   */
  import { onMount, untrack } from 'svelte';
  import Search from '@lucide/svelte/icons/search';
  import X from '@lucide/svelte/icons/x';
  import Gamepad from '@lucide/svelte/icons/gamepad-2';
  import Palette from '@lucide/svelte/icons/palette';
  import Globe from '@lucide/svelte/icons/globe';
  import Database from '@lucide/svelte/icons/database';
  import Wrench from '@lucide/svelte/icons/wrench';
  import GameCategory from '@/components/settings/GameCategory.svelte';
  import LookCategory from '@/components/settings/LookCategory.svelte';
  import OnlineCategory from '@/components/settings/OnlineCategory.svelte';
  import StorageCard from '@/components/settings/StorageCard.svelte';
  import DoctorCard from '@/components/settings/DoctorCard.svelte';
  import AdvancedCategory from '@/components/settings/AdvancedCategory.svelte';
  import HiddenDevNote from '@/components/settings/HiddenDevNote.svelte';
  import SettingsRail from '@/components/settings/SettingsRail.svelte';
  import SettingsSearchResults from '@/components/settings/SettingsSearchResults.svelte';
  import { api } from '@/lib/contract/client';
  import type { StorageStatus } from '@/lib/contract/types';
  import {
    SETTINGS_CATEGORIES,
    advancedSummary,
    categoryOfSection,
    downloadRows,
    downloadsSummary,
    gameSummary,
    isFindKey,
    lookSummary,
    stepCategory,
    storageSummary,
    type SettingsCat,
  } from '@/lib/settings';
  import { settingsNav } from '@/lib/settingsNav.svelte';
  import { sizeText } from '@/lib/storage';
  import { app } from '@/lib/stores/app.svelte';
  import { updates } from '@/lib/stores/update.svelte';
  import { storeManaged } from '@/lib/update';
  import { normalizeUiScale } from '@/lib/uiscale';
  import { cn } from '@/lib/utils';

  const ICONS = { game: Gamepad, look: Palette, online: Globe, storage: Database, advanced: Wrench } as const;

  let storage = $state<StorageStatus | null>(null);
  let findEl = $state<HTMLInputElement | null>(null);
  let listEl = $state<HTMLElement | null>(null);

  onMount(() => {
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
    if (c)
      untrack(() => {
        settingsNav.cat = c;
        settingsNav.query = '';
      });
  });

  const searching = $derived(settingsNav.query.trim() !== '');
  const current = $derived(SETTINGS_CATEGORIES.find((c) => c.id === settingsNav.cat) ?? SETTINGS_CATEGORIES[0]!);

  const summaries = $derived.by((): Record<SettingsCat, string> => {
    const s = app.settings;
    return {
      game: gameSummary(app.channels),
      look: s ? lookSummary(s.appearance.theme, s.appearance.palette, normalizeUiScale(s.appearance.ui_scale)) : '',
      online: s ? downloadsSummary(downloadRows(s, { storeManaged: storeManaged(updates.status) })) : '',
      storage: storageSummary(storage?.total_bytes, sizeText),
      advanced: advancedSummary(s?.advanced.developer_mode ?? false),
    };
  });

  function pick(c: SettingsCat) {
    settingsNav.cat = c;
    settingsNav.query = '';
    document.getElementById('main')?.scrollTo({ top: 0 });
  }

  function listKey(e: KeyboardEvent) {
    const next = stepCategory(settingsNav.cat, e.key);
    if (!next) return;
    e.preventDefault();
    pick(next);
    listEl?.querySelector<HTMLElement>(`[data-cat="${next}"]`)?.focus();
  }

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
</script>

<svelte:window onkeydown={onWindowKey} />

{#if app.settings}
  <div class="@container/settings">
    <div class="grid items-start gap-5 @min-[640px]/settings:grid-cols-[12.5rem_minmax(0,1fr)] @min-[1000px]/settings:grid-cols-[14rem_minmax(0,1fr)] @min-[1000px]/settings:gap-7">
      <div class="bg-background/95 z-10 grid gap-3 @min-[640px]/settings:sticky @min-[640px]/settings:top-0 @min-[640px]/settings:-mt-1 @min-[640px]/settings:pt-1">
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

        <nav aria-label="Settings categories">
          <ul bind:this={listEl} class="flex gap-1 overflow-x-auto @min-[640px]/settings:grid @min-[640px]/settings:gap-0.5 @min-[640px]/settings:overflow-visible">
            {#each SETTINGS_CATEGORIES as c (c.id)}
              {@const Icon = ICONS[c.id]}
              {@const on = !searching && settingsNav.cat === c.id}
              <li class="shrink-0">
                <button
                  type="button"
                  data-cat={c.id}
                  aria-current={on ? 'page' : undefined}
                  class={cn(
                    'focus-visible:ring-ring/60 grid w-full grid-cols-[1.125rem_minmax(0,1fr)] items-start gap-x-2.5 rounded-lg px-2.5 py-2 text-left outline-none focus-visible:ring-2',
                    on ? 'bg-accent text-primary shadow-[inset_3px_0_0_var(--primary)]' : 'hover:bg-accent/55 text-foreground/90',
                  )}
                  onclick={() => pick(c.id)}
                  onkeydown={listKey}
                >
                  <Icon class="mt-0.5 size-4.5" aria-hidden="true" />
                  <span class="text-[13px] font-semibold whitespace-nowrap">{c.name}</span>
                  <span class={cn('col-start-2 hidden truncate text-[11.5px] @min-[640px]/settings:block', on ? 'text-foreground/75' : 'text-muted-foreground')}>{summaries[c.id]}</span>
                </button>
              </li>
            {/each}
          </ul>
        </nav>
        <p class="text-muted-foreground hidden px-1 text-[11.5px] @min-[640px]/settings:block">Changes save as you make them.</p>
      </div>

      <div class="@container/content min-w-0">
        <div class="grid items-start gap-6 @min-[1060px]/content:grid-cols-[minmax(0,48rem)_17rem]">
          <div class="grid min-w-0 gap-4">
            {#if searching}
              <SettingsSearchResults query={settingsNav.query} onclear={() => clearFind()} />
            {:else}
              <div class="grid gap-0.5">
                <h2 class="text-lg font-bold">{current.name}</h2>
                <p class="text-muted-foreground">{current.desc}</p>
              </div>
              {#if current.id === 'game'}
                <GameCategory />
              {:else if current.id === 'look'}
                <LookCategory />
              {:else if current.id === 'online'}
                <OnlineCategory />
              {:else if current.id === 'storage'}
                <StorageCard bind:s={storage} />
                <DoctorCard />
                <HiddenDevNote cat="storage" />
              {:else}
                <AdvancedCategory />
              {/if}
            {/if}
          </div>
          {#if !searching && current.id !== 'online'}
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
