<script lang="ts">
  /**
   * "Show on…" for an assistant's draft: one of this PC's displays, and nothing else (no stream
   * overlay, no phone). It follows new versions there, its keys do nothing, and it goes when the
   * player says so (lib/stores/draftDisplay.svelte.ts).
   */
  import ChevronDown from '@lucide/svelte/icons/chevron-down';
  import Monitor from '@lucide/svelte/icons/monitor';
  import { DropdownMenu } from 'bits-ui';
  import { Button } from '@/components/ui/button';
  import { DISPLAY_SLOTS, displayName } from '@/lib/display';
  import { displayWin } from '@/lib/stores/displayWin.svelte';
  import { displays } from '@/lib/stores/displays.svelte';
  import { draftDisplay } from '@/lib/stores/draftDisplay.svelte';

  let { id, live, menu = $bindable(false) }: { /** The draft. */ id: string; /** With this PC's live values. */ live: boolean; menu?: boolean } = $props();
  $effect(() => displayWin.watch());
  const on = $derived(draftDisplay.slotOf(id));
  const other = $derived(on === null && draftDisplay.on !== null);
  const ITEM = 'data-highlighted:bg-accent data-highlighted:text-accent-foreground flex min-h-7 cursor-default items-center gap-2 rounded-md px-2 py-1 text-[13px] outline-hidden select-none pointer-coarse:min-h-11 [&_svg]:size-3.5 [&_svg]:shrink-0';
</script>

{#if on !== null}
  <span class="flex flex-wrap items-center gap-2 text-[13px]" data-draft-shown-on={on}><Monitor class="size-4 shrink-0" aria-hidden="true" /> On {displayName(on)} <Button size="sm" variant="outline" class="pointer-coarse:min-h-11" onclick={() => void draftDisplay.stop()} aria-label="Stop showing the draft on {displayName(on)}">Stop</Button></span>
{/if}
<DropdownMenu.Root bind:open={menu}>
  <DropdownMenu.Trigger>
    {#snippet child({ props })}<Button {...props} size="sm" variant="outline" class="pointer-coarse:min-h-11" disabled={draftDisplay.busy}>{on === null ? 'Show on…' : 'Move to…'} <ChevronDown aria-hidden="true" /></Button>{/snippet}
  </DropdownMenu.Trigger>
  <DropdownMenu.Portal>
    <DropdownMenu.Content align="end" sideOffset={4} class="bg-popover text-popover-foreground ring-foreground/10 z-50 w-80 max-w-[calc(100vw-1rem)] overflow-y-auto rounded-lg p-1 shadow-md ring-1 outline-hidden">
      <p class="text-muted-foreground px-2 py-1.5 text-[12px]">Marked as a draft, its keys do nothing, and what the display shows now comes back at Stop.{other ? ' It takes the place of your other draft there.' : ''}</p>
      {#each DISPLAY_SLOTS as s (s)}
        {#if s !== on}
          <DropdownMenu.Item class={ITEM} onSelect={() => void draftDisplay.show(id, s, live)}>
            <Monitor aria-hidden="true" /><span class="shrink-0">{displayName(s)}</span>
            <span class="text-muted-foreground min-w-0 flex-1 truncate text-[12px]">{displayWin.isOpen(s) ? `over ${displays.screenName(s)}` : 'closed: opens for it'}</span>
          </DropdownMenu.Item>
        {/if}
      {/each}
    </DropdownMenu.Content>
  </DropdownMenu.Portal>
</DropdownMenu.Root>
