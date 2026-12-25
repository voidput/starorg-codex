<script lang="ts">
  /** A ship's StarOrg Lab pages (lib/lab.ts), as a small icon menu on its row. Opens the browser. */
  import { DropdownMenu } from 'bits-ui';
  import FlaskRound from '@lucide/svelte/icons/flask-round';
  import { Button } from '@/components/ui/button';
  import { LAB_SHIP_PAGES } from '@/lib/lab';
  import { openLab } from '@/lib/links';

  let { name, record, channel }: { name: string; record: string; channel: string } = $props();
  const ITEM = 'data-highlighted:bg-accent data-highlighted:text-accent-foreground flex min-h-8 cursor-default items-center rounded-md px-2 py-1 text-[13px] outline-hidden select-none pointer-coarse:min-h-11';
</script>

<DropdownMenu.Root>
  <DropdownMenu.Trigger>
    {#snippet child({ props })}
      <Button {...props} size="icon-xs" variant="ghost" aria-label="Open {name} in StarOrg Lab" title="Open in StarOrg Lab (your browser)"><FlaskRound aria-hidden="true" /></Button>
    {/snippet}
  </DropdownMenu.Trigger>
  <DropdownMenu.Portal>
    <DropdownMenu.Content align="end" sideOffset={4} class="bg-popover text-popover-foreground ring-foreground/10 z-50 min-w-52 rounded-lg p-1 shadow-md ring-1 outline-hidden">
      <DropdownMenu.Group>
        <DropdownMenu.GroupHeading class="text-muted-foreground px-2 pt-1 pb-1 text-[11.5px] font-medium">Open in StarOrg Lab</DropdownMenu.GroupHeading>
        {#each LAB_SHIP_PAGES as p (p.id)}
          <DropdownMenu.Item class={ITEM} onSelect={() => void openLab(channel, { kind: 'ship', page: p.id, record })}>{p.label}</DropdownMenu.Item>
        {/each}
      </DropdownMenu.Group>
    </DropdownMenu.Content>
  </DropdownMenu.Portal>
</DropdownMenu.Root>
