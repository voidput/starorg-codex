<script lang="ts">
  /**
   * Opens a cockpit: on Cockpits (each card) and in Cockpit view.
   * - "Open": in a display of its own; already open, the display comes to the front (and the line
   *   beside the buttons says which one it is). With every display in use it opens the menu, which
   *   asks which one to replace.
   * - "Open on…": this window, one of the three displays, a paired phone or tablet that can take it
   *   (`devicesFor`), then Edit and Duplicate where the page has them.
   * `design.id` null: the classic pages, on displays only.
   */
  import { DropdownMenu } from 'bits-ui';
  import ChevronDown from '@lucide/svelte/icons/chevron-down';
  import Copy from '@lucide/svelte/icons/copy';
  import Monitor from '@lucide/svelte/icons/monitor';
  import MonitorUp from '@lucide/svelte/icons/monitor-up';
  import AppWindow from '@lucide/svelte/icons/app-window';
  import Pencil from '@lucide/svelte/icons/pencil';
  import Smartphone from '@lucide/svelte/icons/smartphone';
  import { Button } from '@/components/ui/button';
  import { DISPLAY_SLOTS, displayName, type DisplaySlot } from '@/lib/display';
  import { devicesFor } from '@/lib/displaySets';
  import { displayWin } from '@/lib/stores/displayWin.svelte';
  import { displays } from '@/lib/stores/displays.svelte';
  import { lan } from '@/lib/stores/lan.svelte';

  let { design, theme = undefined, from = '', size = 'sm', disabled = false, onhere, onedit, onduplicate, full = false }: { design: { id: string | null; name: string }; /** The theme it opens in; undefined: the display keeps its own. */ theme?: string | null; /** The pack it is from, for the buttons' names. */ from?: string; size?: 'sm' | 'default'; disabled?: boolean; /** Shows it in this window. */ onhere?: () => void; onedit?: () => void; onduplicate?: () => void; /** No room for another design of your own. */ full?: boolean } = $props();

  $effect(() => displayWin.watch());
  $effect(() => lan.watch());
  let menu = $state(false);
  const name = $derived(`${design.name}${from ? ` from ${from}` : ''}`);
  const on = $derived(displays.openWith(design.id));
  const devices = $derived(menu && design.id ? devicesFor(design.id, lan.status, displays.screensNow) : []);
  const off = $derived(disabled || displayWin.busy);

  function open() {
    if (on.length || displays.free) void displays.openScreen(design.id, design.name, theme);
    else menu = true;
  }
  const put = (s: DisplaySlot) => void displays.openOn(s, design.id, design.name, theme);
  const says = (s: DisplaySlot) => (on.includes(s) ? 'shows it now' : displayWin.isOpen(s) ? `replaces ${displays.screenName(s)}` : 'closed: opens');

  const ITEM = 'data-highlighted:bg-accent data-highlighted:text-accent-foreground data-disabled:opacity-50 flex min-h-7 cursor-default items-center gap-2 rounded-md px-2 py-1 text-[13px] outline-hidden select-none pointer-coarse:min-h-11 [&_svg]:size-3.5 [&_svg]:shrink-0';
  const HEAD = 'text-muted-foreground px-2 pt-2 pb-1 text-[11.5px] font-medium';
  const LINE = 'bg-border -mx-1 my-1 h-px';
</script>

<Button {size} class="pointer-coarse:min-h-11" aria-label={on.length ? `Bring ${name} to the front` : `Open ${name}`} disabled={off} onclick={open}><MonitorUp aria-hidden="true" /> {on.length ? 'Bring to front' : 'Open'}</Button>
<DropdownMenu.Root bind:open={menu}>
  <DropdownMenu.Trigger>
    {#snippet child({ props })}
      <Button {...props} {size} variant="outline" class="pointer-coarse:min-h-11" aria-label="Open {name} on…" disabled={off}>Open on… <ChevronDown aria-hidden="true" /></Button>
    {/snippet}
  </DropdownMenu.Trigger>
  <DropdownMenu.Portal>
    <DropdownMenu.Content align="start" sideOffset={4} class="bg-popover text-popover-foreground ring-foreground/10 z-50 max-h-[min(28rem,var(--bits-dropdown-menu-content-available-height))] w-72 max-w-[calc(100vw-1rem)] overflow-y-auto rounded-lg p-1 shadow-md ring-1 outline-hidden">
      {#if !displays.free && !on.length}<p class="px-2 py-1.5 text-[12px]" role="status">All {DISPLAY_SLOTS.length} displays are in use. Pick the one to replace.</p>{/if}
      <DropdownMenu.Group>
        <DropdownMenu.GroupHeading class={HEAD}>Display on this PC</DropdownMenu.GroupHeading>
        {#each DISPLAY_SLOTS as s (s)}
          <DropdownMenu.Item class={ITEM} onSelect={() => put(s)}>
            <Monitor aria-hidden="true" /><span class="shrink-0">{displayName(s)}</span>
            <span class="text-muted-foreground min-w-0 flex-1 truncate text-[12px]">{says(s)}</span>
          </DropdownMenu.Item>
        {/each}
      </DropdownMenu.Group>
      {#if onhere}
        <DropdownMenu.Item class={ITEM} onSelect={onhere}><AppWindow aria-hidden="true" /> This window <span class="text-muted-foreground text-[12px]">full view</span></DropdownMenu.Item>
      {/if}
      {#if devices.length}
        <DropdownMenu.Group>
          <DropdownMenu.GroupHeading class={HEAD}>Phone or tablet</DropdownMenu.GroupHeading>
          {#each devices as d (d.id)}
            <DropdownMenu.Item class={ITEM} onSelect={() => design.id && void displays.sendTo(d, { id: design.id, name: design.name })}>
              <Smartphone aria-hidden="true" /><span class="min-w-0 truncate">{d.name}</span>
              {#if !d.connected}<span class="text-muted-foreground shrink-0 text-[12px]">not connected</span>{/if}
            </DropdownMenu.Item>
          {/each}
        </DropdownMenu.Group>
      {/if}
      {#if onedit || onduplicate}<DropdownMenu.Separator class={LINE} />{/if}
      {#if onedit}<DropdownMenu.Item class={ITEM} onSelect={onedit}><Pencil aria-hidden="true" /> Edit in the Designer</DropdownMenu.Item>{/if}
      {#if onduplicate}<DropdownMenu.Item class={ITEM} disabled={full} onSelect={onduplicate}><Copy aria-hidden="true" /> {full ? 'Duplicate: no room for another' : 'Duplicate to change it'}</DropdownMenu.Item>{/if}
    </DropdownMenu.Content>
  </DropdownMenu.Portal>
</DropdownMenu.Root>
{#if on.length}<span class="text-[12px]" data-open-on>On {on.map((s) => displayName(s).toLowerCase()).join(' and ')}</span>{/if}
