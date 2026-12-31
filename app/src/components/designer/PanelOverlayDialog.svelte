<script lang="ts">
  /**
   * "Use as overlay" (docs/plans/specs/v2-panel-designer.md 7): one of your panels as an OBS
   * Browser Source on the stream overlay, in a look, at a size. A built-in panel or one of a
   * content pack is copied into your panels first, a pack's look into your looks (only your own
   * are served). Then "Add to OBS" (PanelOverlayObs.svelte), as for the preset overlays. The source is saved in the layouts file;
   * the overlay serves it while its switch is on (Overlays & screens > Stream overlay): the panel's own signals
   * only, never who you are, CrimeStat and teammates only with their switches, buttons as state lamps.
   */
  import * as Dialog from '@/components/ui/dialog';
  import { Button } from '@/components/ui/button';
  import { Input } from '@/components/ui/input';
  import LookOptions from './LookOptions.svelte';
  import PanelOverlayObs from './PanelOverlayObs.svelte';
  import { hasTeamPart, type Panel } from '@/lib/designer/panel';
  import { MAX_NAME } from '@/lib/designer/panel';
  import { OVERLAY_H, OVERLAY_W, defaultOverlaySize, freeSlot, type PanelSlot } from '@/lib/designer/overlaySources';
  import { lookIdsInUse, panelIdsInUse, putLook, putOverlay, putPanel } from '@/lib/designer/layouts';
  import { copyName, freshId } from '@/lib/designer/editor';
  import { designer } from '@/lib/designer/store.svelte';
  import { overlayApi, type OverlayStatus } from '@/lib/contract/overlay';
  import { TEAM_ABSENT } from '@/lib/designer/team';
  import { partNeeds } from '@/lib/stores/partNeeds.svelte';
  import { toast } from '@/lib/stores/toast.svelte';
  import { toContractError } from '@/lib/contract/client';

  let { open = $bindable(false), panelId, panel, from = null }: { open: boolean; panelId: string | null; panel: Panel; /** Whose panel it is when not yours ("built-in", "from the pack ..."). */ from?: string | null } = $props();

  const uid = $props.id();
  const sel = 'border-input bg-background h-8 w-full rounded-md border px-2 text-[12.5px] outline-none focus-visible:ring-2 focus-visible:ring-ring/50';
  let name = $state('');
  let look = $state('hud');
  let w = $state(480);
  let h = $state(360);
  let crime = $state(false);
  let mates = $state(false);
  let busy = $state(false);
  let made = $state<PanelSlot | null>(null);
  let status = $state.raw<OverlayStatus | null>(null);

  const own = $derived(!!panelId && Object.hasOwn(designer.data.panels, panelId));
  const hasTeam = $derived(hasTeamPart(panel));
  void partNeeds.ensure();
  const relayGone = $derived(!!partNeeds.met.absent?.includes('relay'));
  const slot = $derived(freeSlot(designer.data.overlays));
  const packLook = $derived(Object.hasOwn(designer.data.looks, look) ? null : (designer.packItems.find((it) => it.ref === look)?.look?.look ?? null));
  const source = $derived(made ? designer.data.overlays[made] : undefined);

  $effect(() => {
    if (!open) return;
    made = null;
    name = panel.name.slice(0, MAX_NAME);
    ({ w, h } = defaultOverlaySize(panel.size.default));
    crime = false;
    mates = false;
    let live = true;
    overlayApi
      .status()
      .then((s) => live && (status = s))
      .catch(() => live && (status = null));
    return () => {
      live = false;
    };
  });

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
          // Only your own panels are served: another is copied first.
          pid = freshId('panel', panelIdsInUse(designer.data));
          next = putPanel(next, pid, { ...structuredClone(panel), name: copyName(panel.name, Object.values(l.panels).map((p) => p.panel.name)) });
        }
        let lid = look;
        if (packLook) {
          lid = freshId('look', lookIdsInUse(designer.data));
          next = putLook(next, lid, { ...structuredClone(packLook), name: copyName(packLook.name, Object.values(l.looks).map((x) => x.name)) });
        }
        return putOverlay(next, target, { name: name.trim().slice(0, MAX_NAME) || panel.name, panel: pid, look: lid, w: clamp(w, OVERLAY_W), h: clamp(h, OVERLAY_H), crime_stat: crime, ...(hasTeam && mates ? { teammates: true } : {}) });
      });
      made = target;
      toast('success', `${name || panel.name} is an overlay source`, own && !packLook ? null : `A copy of ${own ? 'the look' : packLook ? 'the panel and of the look' : 'the panel'} was added to yours.`);
    } catch (e) {
      toast('error', 'Not made', toContractError(e).message);
    } finally {
      busy = false;
    }
  }
</script>

<Dialog.Root bind:open>
  <Dialog.Content class={made ? 'sm:max-w-2xl' : 'sm:max-w-lg'}>
    <Dialog.Header>
      <Dialog.Title>{made ? `${source?.name ?? name} in OBS` : 'Use as overlay'}</Dialog.Title>
      <Dialog.Description>This panel as an OBS Browser Source on this PC, see-through around it. It shows the panel's own values only: never who you are, CrimeStat only if you allow it, and buttons only as their state.</Dialog.Description>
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
            <LookOptions current={look} />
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
        <p class="text-muted-foreground text-[11.5px]">The size of the source in OBS.</p>
        <label class="flex items-start gap-2 text-[12.5px]"><input type="checkbox" class="mt-0.5 size-4" bind:checked={crime} /> <span>Show CrimeStat on stream (off by default, as on the other overlays).</span></label>
        {#if hasTeam && relayGone}
          <p class="text-muted-foreground text-[12.5px]">The team parts draw nothing on stream. {TEAM_ABSENT}.</p>
        {:else if hasTeam}
          <label class="flex items-start gap-2 text-[12.5px]"><input type="checkbox" class="mt-0.5 size-4" bind:checked={mates} /> <span>Show teammates on stream (off by default). Viewers see your teammates' names, ships, hull, shields, health and whether they are down, and the called target. Never where they are. Ask your team first.</span></label>
        {/if}
        {#if !own || packLook}<p class="text-muted-foreground text-[12px]">{own ? 'The look is a pack’s: a copy goes' : packLook ? `The panel is ${from ?? 'built-in'} and the look is a pack’s: a copy of each goes` : `The panel is ${from ?? 'built-in'}: a copy goes`} into yours, and the overlay shows that.</p>{/if}
      {/if}
    {:else if source}
      <PanelOverlayObs id={made} src={source} {status} onleave={() => (open = false)} />
    {/if}
    <Dialog.Footer>
      <Button variant="ghost" onclick={() => (open = false)}>{made ? 'Done' : 'Cancel'}</Button>
      {#if !made}<Button disabled={!slot || busy} onclick={() => void create()}>Make the source</Button>{/if}
    </Dialog.Footer>
  </Dialog.Content>
</Dialog.Root>
