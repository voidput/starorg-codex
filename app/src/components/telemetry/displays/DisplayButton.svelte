<script lang="ts">
  /**
   * The "Open cockpit" button, the same one everywhere it is
   * (docs/plans/specs/telemetry-interactive-cockpit.md section 7). The button opens what was
   * opened last (a display or a set) or closes it (lib/displaySets.ts `buttonDoes`); the arrow
   * beside it lists Close all, the saved sets, the cockpits (yours, ready-made, packs)
   * and "All cockpits…", the page. A cockpit opens in a display of its own; with all of them
   * open the list says so (Cockpits offers to replace one).
   */
  import { DropdownMenu } from 'bits-ui';
  import Check from '@lucide/svelte/icons/check';
  import ChevronDown from '@lucide/svelte/icons/chevron-down';
  import MonitorUp from '@lucide/svelte/icons/monitor-up';
  import { Button, type ButtonVariant } from '@/components/ui/button';
  import { screenGroups } from '@/lib/designer/screenGroups';
  import { BUILTIN_DESIGNS } from '@/lib/designer/builtins/designs';
  import { designer } from '@/lib/designer/store.svelte';
  import { countText } from '@/lib/displaySets';
  import { DISPLAY_SLOTS } from '@/lib/display';
  import { app } from '@/lib/stores/app.svelte';
  import { telePanels } from '@/lib/stores/telePanels.svelte';
  import { displayWin } from '@/lib/stores/displayWin.svelte';
  import { displays } from '@/lib/stores/displays.svelte';
  import { cn } from '@/lib/utils';

  let { variant = 'outline', class: className = '' }: { variant?: ButtonVariant; class?: string } = $props();

  $effect(() => displayWin.watch());

  let open = $state(false);
  $effect(() => {
    if (open) designer.ensure();
  });
  const groups = $derived(open ? screenGroups(designer.designs, designer.packItems, BUILTIN_DESIGNS) : []);
  const openOn = $derived(new Set(displayWin.openSlots.map((s) => displays.opensWith(s))));
  /** A screen that is already open comes to the front; another one needs a free display. */
  const noRoom = (id: string) => displays.free === null && !openOn.has(id);

  const ITEM = 'data-highlighted:bg-accent data-highlighted:text-accent-foreground data-disabled:opacity-50 relative flex min-h-7 cursor-default items-center gap-2 rounded-md py-1 pr-2 pl-7 text-[13px] outline-hidden select-none pointer-coarse:min-h-11';
  const HEAD = 'text-muted-foreground px-2 pt-2 pb-1 text-[11.5px] font-medium';
</script>

{#snippet screen(id: string, name: string)}
  <DropdownMenu.Item class={ITEM} disabled={noRoom(id)} onSelect={() => void displays.openScreen(id, name)}>
    {#if openOn.has(id)}<Check class="absolute left-2 size-3.5" aria-hidden="true" />{/if}
    <span class="truncate">{name}</span>{#if openOn.has(id)}<span class="sr-only">, open</span>{/if}
  </DropdownMenu.Item>
{/snippet}

<div class="inline-flex w-fit" role="group" aria-label="Cockpit displays">
  <Button size="sm" {variant} class={cn('rounded-r-none', className)} onclick={() => void displays.toggle()} disabled={displayWin.busy}>
    <MonitorUp aria-hidden="true" />
    <span class="max-w-60 truncate">{displays.button.label}</span>
  </Button>
  <DropdownMenu.Root bind:open>
    <DropdownMenu.Trigger>
      {#snippet child({ props })}
        <Button {...props} size="sm" {variant} class={cn('-ml-px rounded-l-none px-1.5', className)} aria-label="Pick a cockpit or a display set" disabled={displayWin.busy}><ChevronDown aria-hidden="true" /></Button>
      {/snippet}
    </DropdownMenu.Trigger>
    <DropdownMenu.Portal>
      <DropdownMenu.Content align="end" sideOffset={4} class="bg-popover text-popover-foreground ring-foreground/10 z-50 max-h-[min(28rem,var(--bits-dropdown-menu-content-available-height))] w-72 max-w-[calc(100vw-1rem)] overflow-y-auto rounded-lg p-1 shadow-md ring-1 outline-hidden">
        {#if displayWin.open}
          <DropdownMenu.Item class={ITEM} onSelect={() => void displays.close()}>Close all</DropdownMenu.Item>
          <DropdownMenu.Separator class="bg-border -mx-1 my-1 h-px" />
        {/if}
        {#if displays.sets.length}
          <DropdownMenu.Group>
            <DropdownMenu.GroupHeading class={HEAD}>Display sets</DropdownMenu.GroupHeading>
            {#each displays.sets as s (s.id)}
              <DropdownMenu.Item class={ITEM} onSelect={() => void displays.openSet(s)}>
                <span class="min-w-0 flex-1 truncate">{s.name}</span>
                <span class="text-muted-foreground shrink-0 text-[11.5px]">{countText(s)}</span>
              </DropdownMenu.Item>
            {/each}
          </DropdownMenu.Group>
          <DropdownMenu.Separator class="bg-border -mx-1 my-1 h-px" />
        {/if}
        {#if displays.free === null}<p class="px-2 py-1.5 text-[12px]">All {DISPLAY_SLOTS.length} displays are open. Close one, or replace one on Cockpits.</p>{/if}
        {#each groups as g (g.key)}
          <DropdownMenu.Group>
            <DropdownMenu.GroupHeading class={HEAD}>{g.label}</DropdownMenu.GroupHeading>
            {#each g.screens as s (s.id)}{@render screen(s.id, s.name)}{/each}
          </DropdownMenu.Group>
        {/each}
        {#if !designer.loaded}<p class="text-muted-foreground px-2 py-1.5 text-[12px]" role="status">Reading your cockpits…</p>{/if}
        <DropdownMenu.Separator class="bg-border -mx-1 my-1 h-px" />
        <DropdownMenu.Item class={ITEM} onSelect={() => (telePanels.quickOpen = false, app.go('tele-screens'))}>All cockpits…</DropdownMenu.Item>
      </DropdownMenu.Content>
    </DropdownMenu.Portal>
  </DropdownMenu.Root>
</div>
