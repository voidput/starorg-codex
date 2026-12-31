<script lang="ts">
  /**
   * One panel or look of a content pack or plugin in the Designer's lists, read-only: open to look,
   * Duplicate for a copy of your own. What the import reading left out (dangerous buttons, newer
   * elements, a look that fails a contrast check) is said under its name; a file that does not read
   * is listed with the reason.
   */
  import Copy from '@lucide/svelte/icons/copy';
  import Eye from '@lucide/svelte/icons/eye';
  import Cast from '@lucide/svelte/icons/cast';
  import { Button } from '@/components/ui/button';
  import CustomPanel from './CustomPanel.svelte';
  import WhenSeen from './WhenSeen.svelte';
  import LookPreview from './LookPreview.svelte';
  import { BUILTIN_LOOKS } from '@/lib/designer/look';
  import type { PackItem } from '@/lib/designer/packItems';
  import type { TelemetrySignals } from '@/lib/contract/telemetry';

  let { it, from, sub = '', sample, onopen, onduplicate, onoverlay = undefined }: { it: PackItem; /** Its pack's name. */ from: string; /** A line under its name. */ sub?: string; sample: TelemetrySignals; onopen: (it: PackItem) => void; onduplicate: (it: PackItem) => void; onoverlay?: (it: PackItem) => void } = $props();

  const notes = $derived.by(() => {
    const out: string[] = [];
    const p = it.panel;
    if (p?.removed.length) out.push(`${p.removed.length} dangerous ${p.removed.length === 1 ? 'button' : 'buttons'} removed`);
    if (p?.newer.length) out.push('parts need a newer version');
    if (it.look?.failures.length) out.push('fails a contrast check');
    return out.join('; ');
  });
</script>

{#snippet under()}{#if sub}<span class="text-muted-foreground block truncate text-[11.5px]">{sub}</span>{/if}{/snippet}

{#if it.error}
  <span class="min-w-0"><span class="block truncate text-[13px] font-semibold">{it.name}</span>{@render under()}</span>
  <p class="text-destructive text-[12.5px]">It cannot be used: {it.error}</p>
{:else}
  {#if it.panel}
    <WhenSeen class="h-[150px]"><CustomPanel panel={it.panel.panel} look={BUILTIN_LOOKS.hud} {sample} input="pointer" preview /></WhenSeen>
  {:else if it.look}
    <LookPreview look={it.look.look} {sample} height={130} compact />
  {/if}
  <div class="flex items-center gap-1">
    <span class="min-w-0 flex-1">
      <span class="block truncate text-[13px] font-semibold">{it.name}</span>
      {@render under()}
      {#if notes}<span class="text-warning block text-[11.5px]">{notes}</span>{/if}
    </span>
    <Button size="icon-sm" variant="ghost" aria-label="Open {it.name} from {from} (read-only)" onclick={() => onopen(it)}><Eye aria-hidden="true" /></Button>
    {#if onoverlay}<Button size="icon-sm" variant="ghost" aria-label="Use {it.name} from {from} as an overlay" onclick={() => onoverlay(it)}><Cast aria-hidden="true" /></Button>{/if}
    <Button size="sm" variant="outline" aria-label="Duplicate {it.name} from {from}" onclick={() => onduplicate(it)}><Copy aria-hidden="true" /> Duplicate</Button>
  </div>
{/if}
