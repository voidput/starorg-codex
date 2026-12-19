<script lang="ts">
  /**
   * The Blueprints top bar, the same in every view: All · Owned · Not owned with live counts, the
   * search (blueprint names, makers, mission titles, factions, systems; `/` focuses it), whose
   * ownership counts (characters and channels), the "…" menu (Import from Smart Citizen,
   * Ownership sources, Characters) and, set apart, the view picker. The bar is a size container:
   * the view picker drops its words before the search gets narrow, and on a narrow window the
   * search takes a row of its own.
   */
  import Search from '@lucide/svelte/icons/search';
  import X from '@lucide/svelte/icons/x';
  import UserRound from '@lucide/svelte/icons/user-round';
  import ChevronDown from '@lucide/svelte/icons/chevron-down';
  import Ellipsis from '@lucide/svelte/icons/ellipsis';
  import Check from '@lucide/svelte/icons/check';
  import FileInput from '@lucide/svelte/icons/file-input';
  import ListTree from '@lucide/svelte/icons/list-tree';
  import Users from '@lucide/svelte/icons/users';
  import { DropdownMenu } from 'bits-ui';
  import Segmented from '@/components/common/Segmented.svelte';
  import ChannelBadge from '@/components/common/ChannelBadge.svelte';
  import ViewPicker from './ViewPicker.svelte';
  import { MODES, type BpView } from '@/lib/bpviews';
  import type { OwnedFilter } from '@/lib/bpfinder';
  import { cn } from '@/lib/utils';

  let {
    mode,
    counts,
    onmode,
    search,
    onsearch,
    searchEl = $bindable(null),
    ondown,
    characters,
    picked,
    onpicked,
    channels,
    channel,
    scopeAll,
    onscope,
    tagsUse,
    onimport,
    onsources,
    oncharacters,
    view,
    savedView,
    onview,
    onremember,
  }: {
    mode: OwnedFilter;
    counts: Record<OwnedFilter, number> | null;
    onmode: (m: OwnedFilter) => void;
    search: string;
    onsearch: (s: string) => void;
    searchEl?: HTMLInputElement | null;
    /** Down arrow from the search: to the current view's list. */
    ondown?: () => void;
    characters: { id: string; label: string }[];
    picked: readonly string[];
    onpicked: (ids: string[]) => void;
    channels: string[];
    channel: string;
    scopeAll: boolean;
    onscope: (all: boolean) => void;
    /** Whose blueprints the [Owned] tags use, in words (the Characters item says it). */
    tagsUse: string | null;
    onimport?: () => void;
    onsources?: () => void;
    oncharacters?: () => void;
    view: BpView;
    savedView: BpView;
    onview: (v: BpView) => void;
    onremember: () => void;
  } = $props();

  const modeOpts = $derived(MODES.map((m) => ({ id: m.id, label: counts ? `${m.label} ${counts[m.id]}` : m.label })));
  const who = $derived(picked.length === 0 ? 'Any character' : picked.length === 1 ? (characters.find((c) => c.id === picked[0])?.label ?? '—') : `${picked.length} characters`);
  const pickValue = $derived(picked.length === 0 ? '*' : picked.length === 1 ? picked[0]! : '');

  const menuCls = 'bg-popover text-popover-foreground z-50 min-w-64 rounded-lg border border-input p-1 shadow-xl outline-none';
  const itemCls = 'flex w-full cursor-default items-start gap-2.5 rounded-md px-2.5 py-1.5 text-left text-[12.5px] outline-none select-none data-highlighted:bg-accent data-disabled:opacity-50';
  const headCls = 'text-muted-foreground px-2.5 pt-1.5 pb-1 font-mono text-[10px] font-semibold tracking-[0.12em] uppercase';
</script>

<div class="@container">
  <div class="flex flex-wrap items-center gap-2 @min-[60rem]:flex-nowrap">
    <Segmented ariaLabel="Which blueprints" options={modeOpts} value={mode} onchange={onmode} class="shrink-0" />

    <div
      class="border-input bg-card focus-within:border-primary focus-within:ring-primary/20 order-last flex h-9 min-w-0 basis-full items-center gap-2 rounded-lg border px-3 focus-within:ring-3 @min-[60rem]:order-none @min-[60rem]:basis-auto @min-[60rem]:flex-1"
      role="search"
    >
      <Search class="text-muted-foreground size-4 shrink-0" aria-hidden="true" />
      <input
        bind:this={searchEl}
        type="search"
        aria-label="Search blueprints, makers, missions, factions and systems"
        aria-keyshortcuts="/"
        placeholder="Search blueprints, missions, factions, systems"
        autocomplete="off"
        spellcheck="false"
        class="placeholder:text-muted-foreground min-w-0 flex-1 bg-transparent text-[13.5px] outline-none [&::-webkit-search-cancel-button]:hidden"
        value={search}
        oninput={(e) => onsearch(e.currentTarget.value)}
        onkeydown={(e) => {
          if (e.key === 'Escape' && search) {
            e.preventDefault();
            e.stopPropagation();
            onsearch('');
          } else if (e.key === 'ArrowDown' && ondown) {
            e.preventDefault();
            ondown();
          }
        }}
      />
      {#if search}
        <button type="button" class="text-muted-foreground hover:text-foreground focus-visible:ring-ring/60 rounded-sm outline-none focus-visible:ring-2" aria-label="Clear search" onclick={() => (onsearch(''), searchEl?.focus())}><X class="size-3.5" aria-hidden="true" /></button>
      {:else}
        <kbd class="border-input bg-secondary text-muted-foreground rounded border px-1.5 font-mono text-[11px]" aria-hidden="true">/</kbd>
      {/if}
    </div>

    <DropdownMenu.Root>
      <DropdownMenu.Trigger
        class="border-border bg-card text-muted-foreground hover:border-input hover:text-foreground focus-visible:ring-ring/60 flex h-9 max-w-72 min-w-0 shrink-0 items-center gap-1.5 rounded-lg border px-2.5 text-[12.5px] whitespace-nowrap outline-none focus-visible:ring-2"
        title="Whose ownership counts, and which channels"
      >
        <UserRound class="size-3.5 shrink-0" aria-hidden="true" />
        <span class="hidden @min-[72rem]:inline">Ownership:</span>
        <span class="text-foreground min-w-0 truncate font-semibold">{who}</span>
        {#if scopeAll}<span class="text-primary border-primary/50 rounded-[3px] border px-1 font-mono text-[10px] font-semibold">ALL</span>{:else}<ChannelBadge channel={channel} />{/if}
        <ChevronDown class="size-3 shrink-0" aria-hidden="true" />
      </DropdownMenu.Trigger>
      <DropdownMenu.Portal>
        <DropdownMenu.Content class={menuCls} align="end" sideOffset={6}>
          <DropdownMenu.RadioGroup value={pickValue} onValueChange={(v) => onpicked(v === '*' ? [] : [v])}>
            <DropdownMenu.GroupHeading class={headCls}>Ownership counted for</DropdownMenu.GroupHeading>
            {#each [{ id: '*', label: 'Any of your characters' }, ...characters] as c (c.id)}
              <DropdownMenu.RadioItem value={c.id} class={itemCls}>
                {#snippet children({ checked })}
                  <Check class={cn('mt-0.5 size-3.5 shrink-0', !checked && 'invisible')} aria-hidden="true" />
                  <span class={cn(checked && 'text-primary')}>{c.label}</span>
                {/snippet}
              </DropdownMenu.RadioItem>
            {/each}
          </DropdownMenu.RadioGroup>
          {#if picked.length > 1}<p class="text-muted-foreground px-2.5 py-1 text-[11.5px]">{picked.length} characters are picked under More filters.</p>{/if}
          {#if channels.length > 1}
            <DropdownMenu.Separator class="bg-border my-1 h-px" />
            <DropdownMenu.RadioGroup value={scopeAll ? 'all' : 'channel'} onValueChange={(v) => onscope(v === 'all')}>
              <DropdownMenu.GroupHeading class={headCls}>Channels</DropdownMenu.GroupHeading>
              {#each [{ id: 'channel', label: `${channel} only` }, { id: 'all', label: 'All channels, side by side' }] as c (c.id)}
                <DropdownMenu.RadioItem value={c.id} class={itemCls}>
                  {#snippet children({ checked })}
                    <Check class={cn('mt-0.5 size-3.5 shrink-0', !checked && 'invisible')} aria-hidden="true" />
                    <span class={cn(checked && 'text-primary')}>{c.label}</span>
                  {/snippet}
                </DropdownMenu.RadioItem>
              {/each}
            </DropdownMenu.RadioGroup>
          {/if}
        </DropdownMenu.Content>
      </DropdownMenu.Portal>
    </DropdownMenu.Root>

    <DropdownMenu.Root>
      <DropdownMenu.Trigger
        class="border-border bg-card text-muted-foreground hover:border-input hover:text-foreground focus-visible:ring-ring/60 grid size-9 shrink-0 place-items-center rounded-lg border outline-none focus-visible:ring-2"
        aria-label="Ownership tools"
        title="Ownership tools"
      >
        <Ellipsis class="size-4" aria-hidden="true" />
      </DropdownMenu.Trigger>
      <DropdownMenu.Portal>
        <DropdownMenu.Content class={menuCls} align="end" sideOffset={6}>
          <DropdownMenu.Item class={itemCls} disabled={!onimport} onSelect={() => onimport?.()}>
            <FileInput class="mt-0.5 size-4 shrink-0" aria-hidden="true" />
            <span>Import from Smart Citizen<span class="text-muted-foreground block text-[11px]">Read owned blueprints from its tracker export</span></span>
          </DropdownMenu.Item>
          <DropdownMenu.Item class={itemCls} disabled={!onsources} onSelect={() => onsources?.()}>
            <ListTree class="mt-0.5 size-4 shrink-0" aria-hidden="true" />
            <span>Ownership sources<span class="text-muted-foreground block text-[11px]">Re-scan, re-import, StarOrg Tools, markers</span></span>
          </DropdownMenu.Item>
          <DropdownMenu.Separator class="bg-border my-1 h-px" />
          <DropdownMenu.Item class={itemCls} disabled={!oncharacters} onSelect={() => oncharacters?.()}>
            <Users class="mt-0.5 size-4 shrink-0" aria-hidden="true" />
            <span>Characters<span class="text-muted-foreground block text-[11px]">{tagsUse ? `[Owned] tags use ${tagsUse}` : 'Whose blueprints the [Owned] tags use'}</span></span>
          </DropdownMenu.Item>
        </DropdownMenu.Content>
      </DropdownMenu.Portal>
    </DropdownMenu.Root>

    <ViewPicker value={view} saved={savedView} onpick={onview} {onremember} />
  </div>
</div>
