<script lang="ts">
  /**
   * "Use as overlay" (docs/plans/specs/v2-panel-designer.md 7): one of your panels as an OBS
   * Browser Source on the stream overlay, in a look, at a size. A built-in panel is copied into
   * your panels first (only your own panels are served). The source is saved in the layouts file;
   * the overlay serves it while its switch is on (Cockpit > Sharing): the panel's own signals
   * only, never who you are, CrimeStat only with its switch, buttons as state lamps.
   */
  import Copy from '@lucide/svelte/icons/copy';
  import * as Dialog from '@/components/ui/dialog';
  import { Button } from '@/components/ui/button';
  import { Input } from '@/components/ui/input';
  import { BUILTIN_LOOKS, BUILTIN_LOOK_IDS } from '@/lib/designer/look';
  import type { Panel } from '@/lib/designer/panel';
  import { MAX_NAME } from '@/lib/designer/panel';
  import { OVERLAY_H, OVERLAY_W, defaultOverlaySize, freeSlot, panelOverlayUrl, type PanelSlot } from '@/lib/designer/overlaySources';
  import { panelIdsInUse, putOverlay, putPanel } from '@/lib/designer/layouts';
  import { copyName, freshId } from '@/lib/designer/editor';
  import { designer } from '@/lib/designer/store.svelte';
  import { overlayApi, type OverlayStatus } from '@/lib/contract/overlay';
  import { toast } from '@/lib/stores/toast.svelte';
  import { toContractError } from '@/lib/contract/client';
  import { app } from '@/lib/stores/app.svelte';

  let { open = $bindable(false), panelId, panel }: { open: boolean; panelId: string | null; panel: Panel } = $props();

  const uid = $props.id();
  const sel = 'border-input bg-background h-8 w-full rounded-md border px-2 text-[12.5px] outline-none focus-visible:ring-2 focus-visible:ring-ring/50';
  let name = $state('');
  let look = $state('hud');
  let w = $state(480);
  let h = $state(360);
  let crime = $state(false);
  let busy = $state(false);
  let made = $state<PanelSlot | null>(null);
  let status = $state.raw<OverlayStatus | null>(null);

  const own = $derived(!!panelId && Object.hasOwn(designer.data.panels, panelId));
  const slot = $derived(freeSlot(designer.data.overlays));
  const looks = $derived([...BUILTIN_LOOK_IDS.map((k) => ({ id: k as string, name: BUILTIN_LOOKS[k].name })), ...Object.entries(designer.data.looks).map(([k, l]) => ({ id: k, name: `${l.name} (yours)` }))]);

  $effect(() => {
    if (!open) return;
    made = null;
    name = panel.name.slice(0, MAX_NAME);
    ({ w, h } = defaultOverlaySize(panel.size.default));
    crime = false;
    let live = true;
    overlayApi
      .status()
      .then((s) => live && (status = s))
      .catch(() => live && (status = null));
    return () => {
      live = false;
    };
  });

  const url = $derived(made ? panelOverlayUrl(status?.port ?? 8768, made) : '');
  const clamp = (v: number, [lo, hi]: readonly [number, number]) => Math.max(lo, Math.min(hi, Math.round(v) || lo));

  async function create() {
    if (!slot) return;
    busy = true;
    try {
      const target = slot;
      let pid = panelId ?? '';
      await designer.change((l) => {
        let next = l;
        if (!own) {
          // Only your own panels are served: a built-in is copied first.
          pid = freshId('panel', panelIdsInUse(designer.data));
          next = putPanel(next, pid, { ...structuredClone(panel), name: copyName(panel.name, Object.values(l.panels).map((p) => p.panel.name)) });
        }
        return putOverlay(next, target, { name: name.trim().slice(0, MAX_NAME) || panel.name, panel: pid, look, w: clamp(w, OVERLAY_W), h: clamp(h, OVERLAY_H), crime_stat: crime });
      });
      made = target;
      toast('success', `${name || panel.name} is an overlay source`, own ? null : 'A copy of the built-in panel was added to your panels.');
    } catch (e) {
      toast('error', 'Not made', toContractError(e).message);
    } finally {
      busy = false;
    }
  }
  async function copy() {
    try {
      await navigator.clipboard.writeText(url);
      toast('success', 'URL copied');
    } catch {
      toast('error', 'Could not copy', 'Select the URL and copy it by hand.');
    }
  }
</script>

<Dialog.Root bind:open>
  <Dialog.Content class="sm:max-w-lg">
    <Dialog.Header>
      <Dialog.Title>Use as overlay</Dialog.Title>
      <Dialog.Description>This panel as an OBS Browser Source on this PC, see-through around it. It shows the panel's own values only: never who you are, CrimeStat only if you allow it below, and buttons only as their state.</Dialog.Description>
    </Dialog.Header>
    {#if !made}
      {#if !slot}
        <p class="text-warning text-[13px]" role="status">All 8 panel overlay sources are in use: remove one in Designer > Panels first.</p>
      {:else}
        <div class="grid gap-1">
          <label for="{uid}-n" class="text-[12px] font-medium">Name</label>
          <Input id="{uid}-n" bind:value={name} maxlength={MAX_NAME} />
        </div>
        <div class="grid gap-1">
          <label for="{uid}-l" class="text-[12px] font-medium">Look</label>
          <select id="{uid}-l" class={sel} bind:value={look}>
            {#each looks as l (l.id)}<option value={l.id}>{l.name}</option>{/each}
          </select>
        </div>
        <div class="grid grid-cols-2 gap-2">
          <div class="grid gap-1">
            <label for="{uid}-w" class="text-[12px] font-medium">Width (px)</label>
            <Input id="{uid}-w" type="number" min={OVERLAY_W[0]} max={OVERLAY_W[1]} bind:value={w} />
          </div>
          <div class="grid gap-1">
            <label for="{uid}-h" class="text-[12px] font-medium">Height (px)</label>
            <Input id="{uid}-h" type="number" min={OVERLAY_H[0]} max={OVERLAY_H[1]} bind:value={h} />
          </div>
        </div>
        <p class="text-muted-foreground text-[11.5px]">Give the OBS source the same width and height.</p>
        <label class="flex items-start gap-2 text-[12.5px]"><input type="checkbox" class="mt-0.5 size-4" bind:checked={crime} /> <span>Show CrimeStat on stream (off by default, as on the other overlays).</span></label>
        {#if !own}<p class="text-muted-foreground text-[12px]">A built-in panel: a copy goes into your panels, and the overlay shows the copy.</p>{/if}
      {/if}
    {:else}
      <div class="grid gap-1">
        <label for="{uid}-url" class="text-[12px] font-medium">URL for OBS</label>
        <div class="flex gap-1.5">
          <Input id="{uid}-url" class="mono" readonly value={url} />
          <Button variant="outline" onclick={() => void copy()}><Copy aria-hidden="true" /> Copy</Button>
        </div>
      </div>
      <ol class="text-muted-foreground list-decimal pl-5 text-[12.5px]">
        <li>In OBS, add a Browser Source and paste the URL.</li>
        <li>Set its width to {clamp(w, OVERLAY_W)} and its height to {clamp(h, OVERLAY_H)}.</li>
        <li>Leave "Shutdown source when not visible" off, so the panel stays up to date.</li>
      </ol>
      {#if status && !status.available}
        <p class="text-warning text-[12.5px]" role="status">The stream overlay is not part of this build.</p>
      {:else if status && !status.enabled}
        <p class="text-warning text-[12.5px]" role="status">The stream overlay is off: nothing is served until you turn it on.
          <Button size="xs" variant="link" class="h-auto p-0" onclick={() => ((open = false), app.go('tele-sharing'))}>Open Cockpit > Sharing</Button></p>
      {/if}
    {/if}
    <Dialog.Footer>
      <Button variant="ghost" onclick={() => (open = false)}>{made ? 'Done' : 'Cancel'}</Button>
      {#if !made}<Button disabled={!slot || busy} onclick={() => void create()}>Make the source</Button>{/if}
    </Dialog.Footer>
  </Dialog.Content>
</Dialog.Root>
