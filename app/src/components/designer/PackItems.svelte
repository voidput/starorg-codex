<script lang="ts">
  /**
   * Designer > Panels and Looks: the items of the content packs that are switched on (Settings >
   * Add-ons > Packs), grouped by pack, read-only: open to look, Duplicate for a copy of your
   * own. What the import reading left out (dangerous buttons, newer elements, a look that fails
   * a contrast check) is said under each; a file that does not read is listed with the reason.
   */
  import Copy from '@lucide/svelte/icons/copy';
  import Eye from '@lucide/svelte/icons/eye';
  import Cast from '@lucide/svelte/icons/cast';
  import { Button } from '@/components/ui/button';
  import CustomPanel from './CustomPanel.svelte';
  import LookPreview from './LookPreview.svelte';
  import { BUILTIN_LOOKS } from '@/lib/designer/look';
  import { groupKey, groupLabel, packGroups, type PackItem } from '@/lib/designer/packItems';
  import { designer } from '@/lib/designer/store.svelte';
  import type { TelemetrySignals } from '@/lib/contract/telemetry';

  let { kind, sample, onopen, onduplicate, onoverlay = undefined }: { kind: 'panel' | 'look'; sample: TelemetrySignals; onopen: (it: PackItem) => void; onduplicate: (it: PackItem) => void; onoverlay?: (it: PackItem) => void } = $props();
  const groups = $derived(packGroups(designer.packItems, kind));

  function notes(it: PackItem): string[] {
    const out: string[] = [];
    const p = it.panel;
    if (p?.removed.length) out.push(`${p.removed.length} dangerous ${p.removed.length === 1 ? 'button' : 'buttons'} removed`);
    if (p?.newer.length) out.push('parts need a newer version');
    if (it.look?.failures.length) out.push('fails a contrast check');
    return out;
  }
</script>

{#if designer.packError}<p class="text-warning text-[12.5px]" role="status">The packs' and plugins' {kind}s could not be read: {designer.packError}</p>{/if}
{#each groups as g (groupKey(g))}
  <section aria-label="{kind === 'panel' ? 'Panels' : 'Looks'} from the {g.plugin ? 'plugin' : 'pack'} {g.name}" class="grid gap-2">
    <h2 class="text-[15px] font-semibold">{groupLabel(g)} <span class="text-muted-foreground text-[12.5px] font-normal">{g.local ? 'local, ' : ''}read-only: Duplicate to change one</span></h2>
    <ul class="grid gap-3 {kind === 'panel' ? 'grid-cols-[repeat(auto-fill,minmax(250px,1fr))]' : 'grid-cols-[repeat(auto-fill,minmax(280px,1fr))]'}">
      {#each g.items as it, i (`${it.ref} ${i}`)}
        <li class="dz-box grid min-w-0 grid-cols-[minmax(0,1fr)] content-start gap-2 p-2.5">
          {#if it.error}
            <span class="truncate text-[13px] font-semibold">{it.name}</span>
            <p class="text-destructive text-[12.5px]">It cannot be used: {it.error}</p>
          {:else}
            {#if it.panel}
              <div class="h-[150px]" inert><CustomPanel panel={it.panel.panel} look={BUILTIN_LOOKS.hud} {sample} input="pointer" preview /></div>
            {:else if it.look}
              <LookPreview look={it.look.look} {sample} height={130} compact />
            {/if}
            <div class="flex items-center gap-1">
              <span class="min-w-0 flex-1">
                <span class="block truncate text-[13px] font-semibold">{it.name}</span>
                {#if notes(it).length}<span class="text-warning block text-[11.5px]">{notes(it).join('; ')}</span>{/if}
              </span>
              <Button size="icon-sm" variant="ghost" aria-label="Open {it.name} from {g.name} (read-only)" onclick={() => onopen(it)}><Eye aria-hidden="true" /></Button>
              {#if onoverlay}<Button size="icon-sm" variant="ghost" aria-label="Use {it.name} from {g.name} as an overlay" onclick={() => onoverlay(it)}><Cast aria-hidden="true" /></Button>{/if}
              <Button size="sm" variant="outline" aria-label="Duplicate {it.name} from {g.name}" onclick={() => onduplicate(it)}><Copy aria-hidden="true" /> Duplicate</Button>
            </div>
          {/if}
        </li>
      {/each}
    </ul>
  </section>
{/each}
