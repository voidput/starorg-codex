<script lang="ts">
  /**
   * Picks the theme cockpits are drawn in (lib/designer/viewer.ts `pageLook`): each cockpit's own,
   * the ship maker's colours, or one look for all of it, each with its colours beside its name.
   */
  import { DropdownMenu } from 'bits-ui';
  import Check from '@lucide/svelte/icons/check';
  import ChevronDown from '@lucide/svelte/icons/chevron-down';
  import { Button } from '@/components/ui/button';
  import { designer } from '@/lib/designer/store.svelte';
  import type { Look } from '@/lib/designer/look';
  import { MAKER_NAME, OWN_NAME, swatch, themeGroups, themeName } from '@/lib/designer/themes';
  import { THEME_MAKER } from '@/lib/designer/viewer';

  let { value, label, own = OWN_NAME, onchange }: { value: string | null; /** What it is the theme of, for its name. */ label: string; /** What no theme is called there. */ own?: string; onchange: (theme: string | null) => void } = $props();

  $effect(() => designer.ensure());
  const groups = $derived(themeGroups(designer.looks));
  const name = $derived(value && !designer.loaded && themeName(value, designer.looks) === 'Missing look' ? 'Reading your looks…' : value ? themeName(value, designer.looks) : own);
  const shown = $derived(groups.flatMap((g) => g.items).find((x) => x.id === value)?.look ?? null);

  const ITEM = 'data-highlighted:bg-accent data-highlighted:text-accent-foreground flex min-h-8 cursor-default items-center gap-2 rounded-md px-2 py-1 text-[13px] outline-hidden select-none pointer-coarse:min-h-11';
  const HEAD = 'text-muted-foreground px-2 pt-2 pb-1 text-[11.5px] font-medium';
</script>

{#snippet colours(look: Look)}
  {@const s = swatch(look)}
  <span class="flex h-4 w-14 shrink-0 gap-0.5 rounded-sm border p-0.5" style:background={s.ground} aria-hidden="true">
    {#each s.colours as c (c)}<span class="min-w-0 flex-1 rounded-[1px]" style:background={c}></span>{/each}
  </span>
{/snippet}
{#snippet item(id: string, words: string, note: string, look: Look | null)}
  <DropdownMenu.RadioItem value={id} class={ITEM} data-theme-item={id}>
    {#snippet children({ checked })}
      <Check class="size-3.5 shrink-0 {checked ? '' : 'invisible'}" aria-hidden="true" />
      {#if look}{@render colours(look)}{/if}
      <span class="min-w-0"><span class="block truncate">{words}</span>{#if note}<span class="text-muted-foreground block text-[11.5px]">{note}</span>{/if}</span>
    {/snippet}
  </DropdownMenu.RadioItem>
{/snippet}

<DropdownMenu.Root>
  <DropdownMenu.Trigger>
    {#snippet child({ props })}
      <Button {...props} variant="outline" class="max-w-64 pointer-coarse:min-h-11" aria-label="{label}: {name}" data-theme-picker={value ?? ''}>
        {#if shown}{@render colours(shown)}{/if}<span class="truncate">{name}</span> <ChevronDown aria-hidden="true" />
      </Button>
    {/snippet}
  </DropdownMenu.Trigger>
  <DropdownMenu.Portal>
    <DropdownMenu.Content align="start" sideOffset={4} class="bg-popover text-popover-foreground ring-foreground/10 z-50 max-h-[min(32rem,var(--bits-dropdown-menu-content-available-height))] w-[30rem] max-w-[calc(100vw-1rem)] overflow-y-auto rounded-lg p-1 shadow-md ring-1 outline-hidden">
      <DropdownMenu.RadioGroup value={value ?? ''} onValueChange={(v) => onchange(v || null)}>
        {@render item('', own, '', null)}
        {@render item(THEME_MAKER, MAKER_NAME, 'Follows the ship you fly', null)}
        {#each groups as g (g.key)}
          <DropdownMenu.GroupHeading class={HEAD}>{g.label}</DropdownMenu.GroupHeading>
          {#each g.items as x (x.id)}{@render item(x.id, x.name, x.note, x.look)}{/each}
        {/each}
      </DropdownMenu.RadioGroup>
    </DropdownMenu.Content>
  </DropdownMenu.Portal>
</DropdownMenu.Root>
