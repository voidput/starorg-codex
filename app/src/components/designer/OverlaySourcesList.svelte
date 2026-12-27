<script lang="ts">
  /**
   * Your panel overlay sources (docs/plans/specs/v2-panel-designer.md 7): each with its panel,
   * look, size and OBS URL; Add to OBS, Copy, and Remove with Undo. Served by the stream overlay while its
   * switch is on.
   */
  import Copy from '@lucide/svelte/icons/copy';
  import Trash2 from '@lucide/svelte/icons/trash-2';
  import { Button } from '@/components/ui/button';
  import * as Dialog from '@/components/ui/dialog';
  import PanelOverlayObs from './PanelOverlayObs.svelte';
  import { PANEL_SLOTS, panelOverlayUrl, type OverlaySource, type PanelSlot } from '@/lib/designer/overlaySources';
  import { dropOverlay, putOverlay } from '@/lib/designer/layouts';
  import { lookFor } from '@/lib/designer/viewer';
  import { designer } from '@/lib/designer/store.svelte';
  import { overlayApi, type OverlayStatus } from '@/lib/contract/overlay';
  import { toast } from '@/lib/stores/toast.svelte';
  import { toContractError } from '@/lib/contract/client';

  let { ondesign }: { /** "Make a design from this": the source as the start of an overlay design. */ ondesign?: (src: OverlaySource) => void } = $props();

  let obsFor = $state<PanelSlot | null>(null);
  const obsSrc = $derived(obsFor ? designer.data.overlays[obsFor] : undefined);
  let status = $state.raw<OverlayStatus | null>(null);
  const list = $derived(PANEL_SLOTS.flatMap((s) => (designer.data.overlays[s] ? [{ slot: s, src: designer.data.overlays[s]! }] : [])));
  $effect(() => {
    if (!list.length) return;
    let live = true;
    overlayApi
      .status()
      .then((s) => live && (status = s))
      .catch(() => {});
    return () => {
      live = false;
    };
  });
  const port = $derived(status?.port ?? 8768);

  async function copy(u: string) {
    try {
      await navigator.clipboard.writeText(u);
      toast('success', 'URL copied');
    } catch {
      toast('error', 'Could not copy', 'Select the URL and copy it by hand.');
    }
  }
  async function remove(slot: (typeof PANEL_SLOTS)[number]) {
    const src = designer.data.overlays[slot]!;
    try {
      await designer.change((l) => dropOverlay(l, slot));
      toast('info', `Removed ${src.name}`, 'OBS shows nothing at its URL now. Undo puts it back.', {
        label: 'Undo',
        run: () => void designer.change((l) => putOverlay(l, slot, src)).catch((e) => toast('error', 'Not restored', toContractError(e).message)),
      });
    } catch (e) {
      toast('error', 'Not removed', toContractError(e).message);
    }
  }
</script>

{#if list.length}
  <section aria-labelledby="dz-ov-h" class="grid gap-2">
    <h2 id="dz-ov-h" class="text-[15px] font-semibold">Single panels on the stream overlay <span class="text-muted-foreground text-[12.5px] font-normal">({list.length} of {PANEL_SLOTS.length})</span></h2>
    {#if status && !status.enabled}<p class="text-warning text-[12.5px]" role="status">The stream overlay is off (Overlays & screens > Stream overlay): these URLs show nothing until it is on.</p>{/if}
    <ul class="grid gap-1.5">
      {#each list as { slot, src } (slot)}
        <li class="dz-box flex flex-wrap items-center gap-2 px-3 py-2">
          <span class="min-w-0 flex-1">
            <span class="block truncate text-[13px] font-semibold">{src.name}</span>
            <span class="text-muted-foreground block truncate text-[11.5px]">{designer.data.panels[src.panel]?.panel.name ?? 'missing panel: draws nothing'} · {lookFor(src.look, designer.data.looks).name} · {src.w} x {src.h}{src.crime_stat ? ' · CrimeStat shown' : ''}{src.teammates ? ' · Teammates shown' : ''}</span>
            <span class="mono text-muted-foreground block truncate text-[11.5px]">{panelOverlayUrl(port, slot)}</span>
          </span>
          <Button size="sm" variant="outline" aria-label="Add {src.name} to OBS" onclick={() => (obsFor = slot)}>Add to OBS</Button>
          <Button size="sm" variant="outline" aria-label="Copy the URL of {src.name}" onclick={() => void copy(panelOverlayUrl(port, slot))}><Copy aria-hidden="true" /> Copy URL</Button>
          {#if ondesign}<Button size="sm" variant="outline" aria-label="Make a design from {src.name}" onclick={() => ondesign(src)}>Make a design from this</Button>{/if}
          <Button size="icon-sm" variant="ghost" aria-label="Remove {src.name}" onclick={() => void remove(slot)}><Trash2 aria-hidden="true" /></Button>
        </li>
      {/each}
    </ul>
  </section>
{/if}

{#if obsFor && obsSrc}
  <Dialog.Root bind:open={() => obsFor !== null, (v) => !v && (obsFor = null)}>
    <Dialog.Content class="sm:max-w-2xl">
      <Dialog.Header>
        <Dialog.Title>{obsSrc.name} in OBS</Dialog.Title>
        <Dialog.Description>This panel as an OBS Browser Source on this PC.</Dialog.Description>
      </Dialog.Header>
      <PanelOverlayObs id={obsFor} src={obsSrc} {status} onleave={() => (obsFor = null)} />
      <Dialog.Footer><Button variant="ghost" onclick={() => (obsFor = null)}>Done</Button></Dialog.Footer>
    </Dialog.Content>
  </Dialog.Root>
{/if}
