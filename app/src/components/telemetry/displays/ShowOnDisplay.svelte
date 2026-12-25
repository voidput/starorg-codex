<script lang="ts">
  /**
   * "Show on display": puts a screen design on a telemetry display. None open: opens one. One
   * open: that one. More open: a menu asks which, or takes a new one while there is room.
   */
  import { DropdownMenu } from 'bits-ui';
  import ChevronDown from '@lucide/svelte/icons/chevron-down';
  import MonitorUp from '@lucide/svelte/icons/monitor-up';
  import { Button } from '@/components/ui/button';
  import { showOnDisplay } from '@/lib/designer/show';
  import { displayName, type DisplaySlot } from '@/lib/display';
  import { displayWin } from '@/lib/stores/displayWin.svelte';
  import { displays } from '@/lib/stores/displays.svelte';

  let { design, label = 'Show on display', from = '', size = 'sm', disabled = false, class: className = '' }: { design: { id: string; name: string }; label?: string; /** The pack it is from, for the button's name. */ from?: string; size?: 'sm' | 'default'; disabled?: boolean; class?: string } = $props();

  $effect(() => displayWin.watch());
  const ask = $derived(displayWin.openSlots.length > 1);
  const name = $derived(`Show ${design.name}${from ? ` from ${from}` : ''} on ${ask ? 'a display' : 'the display window'}`);
  const show = (slot?: DisplaySlot) => void showOnDisplay(design, slot);
  const ITEM = 'data-highlighted:bg-accent data-highlighted:text-accent-foreground flex min-h-7 cursor-default items-center gap-2 rounded-md px-2 py-1 text-[13px] outline-hidden select-none pointer-coarse:min-h-11';
</script>

{#if ask}
  <DropdownMenu.Root>
    <DropdownMenu.Trigger>
      {#snippet child({ props })}
        <Button {...props} {size} variant="outline" class={className} aria-label={name} disabled={disabled || displayWin.busy}><MonitorUp aria-hidden="true" /> {label} <ChevronDown aria-hidden="true" /></Button>
      {/snippet}
    </DropdownMenu.Trigger>
    <DropdownMenu.Portal>
      <DropdownMenu.Content align="start" sideOffset={4} class="bg-popover text-popover-foreground ring-foreground/10 z-50 w-64 max-w-[calc(100vw-1rem)] rounded-lg p-1 shadow-md ring-1 outline-hidden">
        {#each displayWin.openSlots as s (s)}
          <DropdownMenu.Item class={ITEM} onSelect={() => show(s)}>
            <span class="shrink-0">{displayName(s)}</span>
            <span class="text-muted-foreground min-w-0 flex-1 truncate text-[12px]">shows {displays.screenName(s)}</span>
          </DropdownMenu.Item>
        {/each}
        {#if displays.free}
          {const free = $derived(displays.free)}
          <DropdownMenu.Separator class="bg-border -mx-1 my-1 h-px" />
          <DropdownMenu.Item class={ITEM} onSelect={() => free && show(free)}>A new display</DropdownMenu.Item>
        {/if}
      </DropdownMenu.Content>
    </DropdownMenu.Portal>
  </DropdownMenu.Root>
{:else}
  <Button {size} variant="outline" class={className} aria-label={name} disabled={disabled || displayWin.busy} onclick={() => show()}><MonitorUp aria-hidden="true" /> {label}</Button>
{/if}
