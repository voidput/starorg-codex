<script lang="ts">
  /**
   * Designer > Overlays (docs/plans/specs/overlay-designer.md): your overlay designs, each a whole
   * stream overlay behind one Browser Source; the ready-made ones and the packs' to start from; and
   * the single panels already used as overlays, which a design can start from too.
   */
  import Copy from '@lucide/svelte/icons/copy';
  import FileUp from '@lucide/svelte/icons/file-up';
  import Pencil from '@lucide/svelte/icons/pencil';
  import Plus from '@lucide/svelte/icons/plus';
  import MonitorUp from '@lucide/svelte/icons/monitor-up';
  import Share2 from '@lucide/svelte/icons/share-2';
  import Trash2 from '@lucide/svelte/icons/trash-2';
  import { Button } from '@/components/ui/button';
  import ToneBadge from '@/components/common/ToneBadge.svelte';
  import ArrangeButton from './ArrangeButton.svelte';
  import ImportDialog from './ImportDialog.svelte';
  import OverlayCard from './OverlayCard.svelte';
  import OverlayDesignObs from './OverlayDesignObs.svelte';
  import OverlayEditor from './OverlayEditor.svelte';
  import OverlaySourcesList from './OverlaySourcesList.svelte';
  import ShareDialog from './ShareDialog.svelte';
  import ThemePicker from './ThemePicker.svelte';
  import { BUILTIN_PANELS } from '@/lib/designer/builtins/index';
  import { BUILTIN_OVERLAYS } from '@/lib/designer/builtins/overlays';
  import { gate, overlayNeeds } from '@/lib/designer/partConditions';
  import { partNeeds } from '@/lib/stores/partNeeds.svelte';
  import { MAX_OVERLAYS, blankOverlay, freeOverlaySlot, fromSource, isOverlaySlot, overlayDesignUrl, type OverlayDesign, type OverlaySlot } from '@/lib/designer/overlayDesigns';
  import { addImport } from '@/lib/designer/addImport';
  import { copyName } from '@/lib/designer/editor';
  import { dropOverlayDesign, restoreOverlayDesign } from '@/lib/designer/layouts';
  import { groupKey, groupLabel, packGroups, shareOverlay, type DesignShare, type PackItem } from '@/lib/designer/packItems';
  import { TEAM_OFF_STREAM, hasTeamParts } from '@/lib/designer/overlayUse';
  import type { OverlaySource } from '@/lib/designer/overlaySources';
  import { THEME_MAKER, panelFor } from '@/lib/designer/viewer';
  import { designer } from '@/lib/designer/store.svelte';
  import { overlayApi, type OverlayStatus } from '@/lib/contract/overlay';
  import { app } from '@/lib/stores/app.svelte';
  import { gameOverlay } from '@/lib/stores/gameOverlay.svelte';
  import { showInGame } from '@/lib/showInGame';
  import { toast } from '@/lib/stores/toast.svelte';
  import { toContractError } from '@/lib/contract/client';

  let { initial = null }: { initial?: string | null } = $props();

  let editing = $state.raw<{ slot: OverlaySlot | null; start: OverlayDesign; key: number } | null>(null);
  let importing = $state(false);
  let share = $state.raw<DesignShare | null>(null);
  let inObs = $state.raw<OverlayDesign | null>(null);
  let status = $state.raw<OverlayStatus | null>(null);
  let theme = $state<string | null>(null);
  let keySeq = 0;
  gameOverlay.ensure();
  void partNeeds.ensure();
  /** The ready-made overlays whose parts can work now (lib/designer/partConditions.ts). */
  const ready = $derived(gate(BUILTIN_OVERLAYS, (b) => overlayNeeds(b.design, (r) => BUILTIN_PANELS[r]), partNeeds.met, 'overlays'));
  const names = $derived(designer.overlays.map((d) => d.name));
  const full = $derived(freeOverlaySlot(designer.data.overlayDesigns, designer.data.unread.overlayDesigns) === null);
  const packs = $derived(packGroups(designer.packItems, 'overlay'));
  const unread = $derived(Object.keys(designer.data.unread.overlayDesigns).length);

  $effect(() => {
    let live = true;
    overlayApi
      .status()
      .then((s) => live && (status = s))
      .catch(() => {});
    return () => {
      live = false;
    };
  });

  function open(slot: OverlaySlot | null, start: OverlayDesign) {
    editing = { slot, start, key: ++keySeq };
  }
  /** "Make a design from this": the team it shows on stream does not come along, so say so. */
  function fromPanel(src: OverlaySource) {
    const d = { ...fromSource('overlay', src), name: copyName(src.name, names) };
    if (src.teammates && hasTeamParts(d, (ref) => panelFor(ref, designer.panels))) toast('warning', 'Your team is not on the stream in this design', TEAM_OFF_STREAM);
    open(null, d);
  }
  let opened = false;
  $effect(() => {
    if (opened || !initial || !designer.loaded) return;
    opened = true;
    if (initial === 'new') open(null, blankOverlay('overlay'));
    else if (isOverlaySlot(initial) && designer.data.overlayDesigns[initial]) open(initial, designer.data.overlayDesigns[initial]!);
    else {
      const b = BUILTIN_OVERLAYS.find((x) => x.design.id === initial);
      if (b) use(b.design);
    }
  });

  /** Asked from elsewhere while this tab is open (Build on screen's Open in editor): that overlay's editor, unless one with unsaved changes is open. */
  $effect(() => {
    const next = designer.editNext;
    if (!isOverlaySlot(next) || !designer.loaded) return;
    designer.editNext = null;
    const d = designer.data.overlayDesigns[next];
    if (!d || editing?.slot === next || app.draft) return;
    open(next, d);
  });

  /** A ready-made overlay in the theme it is shown in. */
  function themed(d: OverlayDesign): OverlayDesign {
    if (!theme) return d;
    return theme === THEME_MAKER ? { ...d, follow_maker: true } : { ...d, look: theme };
  }
  const copy = (d: OverlayDesign): OverlayDesign => ({ ...structuredClone(d), id: 'overlay', name: copyName(d.name, names) });
  /** A ready-made one keeps its own name while none of yours has it. */
  const use = (d: OverlayDesign) => open(null, { ...structuredClone(themed(d)), id: 'overlay', name: names.includes(d.name) ? copyName(d.name, names) : d.name });

  async function remove(d: OverlayDesign) {
    const slot = d.id as OverlaySlot;
    try {
      await designer.change((l) => dropOverlayDesign(l, slot));
      toast('info', `Deleted ${d.name}`, 'OBS shows nothing at its address now. Undo puts it back.', {
        label: 'Undo',
        run: () => void restore(d, slot),
      });
    } catch (e) {
      toast('error', 'Not deleted', toContractError(e).message);
    }
  }
  async function restore(d: OverlayDesign, slot: OverlaySlot) {
    let to = slot;
    try {
      await designer.change((l) => {
        const r = restoreOverlayDesign(l, slot, d);
        to = r.slot;
        return r.parts;
      });
      toast('success', `${d.name} is back`, to === slot ? undefined : 'Another overlay took its place, so it has a new address: add it to OBS again.');
    } catch (e) {
      toast('error', 'Not restored', e instanceof Error && !('code' in e) ? e.message : toContractError(e).message);
    }
  }
  async function fromPack(it: PackItem) {
    if (!it.overlay) return;
    try {
      const r = await addImport(it.overlay.preview);
      if (!r.overlay) return;
      toast('success', `Added ${r.overlay.name}`, 'Your own copy, with its panels and looks.');
      open(r.overlay.id as OverlaySlot, r.overlay);
    } catch (e) {
      toast('error', 'Not added', e instanceof Error && !('code' in e) ? e.message : toContractError(e).message);
    }
  }
  async function copyUrl(slot: string) {
    try {
      await navigator.clipboard.writeText(overlayDesignUrl(status?.port ?? 8768, slot));
      toast('success', 'Address copied');
    } catch {
      toast('error', 'Could not copy', 'Add to OBS shows the address too.');
    }
  }
</script>

{#if editing}
  {#key editing.key}
    <OverlayEditor slot={editing.slot} start={editing.start} onclose={() => (editing = null)} oncopy={(d) => open(null, d)} />
  {/key}
{:else}
  <div class="grid gap-5">
    <div class="flex flex-wrap items-center gap-2">
      <Button disabled={full} onclick={() => open(null, { ...blankOverlay('overlay'), name: copyName('My overlay', names) })}><Plus aria-hidden="true" /> New overlay</Button>
      <Button variant="outline" disabled={full} onclick={() => (importing = true)}><FileUp aria-hidden="true" /> Import…</Button>
      <p class="text-muted-foreground min-w-0 flex-1 text-[12.5px]">A whole overlay for your stream or over the game: place panels anywhere on a canvas, say when each shows, then add it to OBS or show it in game.{full ? ` You have ${MAX_OVERLAYS}: delete one to add another.` : ''}</p>
    </div>
    {#if status && !status.enabled && designer.overlays.length}<p class="text-warning text-[12.5px]" role="status">The stream overlay is off (Overlays & screens > Stream overlay): these show nothing in OBS until it is on.</p>{/if}
    {#if unread}<p class="text-warning text-[12.5px]" role="status">{unread === 1 ? '1 overlay was' : `${unread} overlays were`} made by a newer version, or cannot be read: kept as they are.</p>{/if}

    {#if !designer.overlays.length}
      <p class="text-muted-foreground text-[13px]">No overlay of your own yet. Start from a ready-made one below, or with New overlay.</p>
    {:else}
      <ul class="grid grid-cols-[repeat(auto-fill,minmax(min(100%,320px),1fr))] gap-3" aria-label="Your overlays">
        {#each designer.overlays as d (d.id)}
          <OverlayCard design={d}>
            {#if gameOverlay.on && gameOverlay.status?.prefs.design === d.id}<div><ToneBadge tone="success" label="Shows over the game" /></div>{/if}
            <div class="flex flex-wrap items-center gap-1">
              <Button size="sm" variant="outline" aria-label="Edit {d.name}" onclick={() => open(d.id as OverlaySlot, d)}><Pencil aria-hidden="true" /> Edit</Button>
              <Button size="sm" variant="outline" aria-label="Add {d.name} to OBS" onclick={() => (inObs = d)}>Add to OBS</Button>
              <Button size="sm" variant="outline" aria-label="Show {d.name} in game" onclick={() => void showInGame(d)}><MonitorUp aria-hidden="true" /> Show in game</Button>
              <ArrangeButton slot={d.id} name={d.name} />
              <Button size="sm" variant="ghost" aria-label="Copy the address of {d.name}" onclick={() => void copyUrl(d.id)}>Copy address</Button>
              <span class="flex-1"></span>
              <Button size="icon-sm" variant="ghost" aria-label="Duplicate {d.name}" disabled={full} onclick={() => open(null, copy(d))}><Copy aria-hidden="true" /></Button>
              <Button size="icon-sm" variant="ghost" aria-label="Share {d.name}" onclick={() => (share = shareOverlay(d, app.overview?.app_version ?? '', designer.data.panels, designer.data.looks, designer.packItems))}><Share2 aria-hidden="true" /></Button>
              <Button size="icon-sm" variant="ghost" aria-label="Delete {d.name}" onclick={() => void remove(d)}><Trash2 aria-hidden="true" /></Button>
            </div>
          </OverlayCard>
        {/each}
      </ul>
    {/if}

    <section class="grid gap-2" aria-labelledby="dz-ovr-h">
      <div class="flex flex-wrap items-end justify-between gap-2">
        <div>
          <h2 id="dz-ovr-h" class="text-[15px] font-semibold">Ready-made <span class="text-muted-foreground text-[12.5px] font-normal">({ready.offered.length})</span></h2>
          <p class="text-muted-foreground text-[12.5px]">Pick a theme, then use one as your own to change. Drawn with made-up values.</p>
        </div>
        <ThemePicker value={theme} label="Theme of the ready-made overlays" own="HUD look" onchange={(t) => (theme = t)} />
      </div>
      <ul class="grid grid-cols-[repeat(auto-fill,minmax(min(100%,320px),1fr))] gap-3">
        {#each ready.offered as b (b.design.id)}
          <OverlayCard design={themed(b.design)} about={b.about} sample={b.sample} alerts={b.alerts}>
            <div><Button size="sm" variant="outline" aria-label="Use {b.design.name}" disabled={full} onclick={() => use(b.design)}><Copy aria-hidden="true" /> Use this</Button></div>
          </OverlayCard>
        {/each}
      </ul>
      {#each ready.foot as line (line)}<p class="text-muted-foreground text-[12.5px]" data-ready-foot>{line}</p>{/each}
    </section>

    {#each packs as g (groupKey(g))}
      <section aria-label="Overlays from the {g.plugin ? 'plugin' : 'pack'} {g.name}" class="grid gap-2">
        <h2 class="text-[15px] font-semibold">{groupLabel(g)} <span class="text-muted-foreground text-[12.5px] font-normal">{g.local ? 'local, ' : ''}read-only: use one as your own to change it</span></h2>
        <ul class="grid grid-cols-[repeat(auto-fill,minmax(min(100%,320px),1fr))] gap-3">
          {#each g.items as it, i (`${it.ref} ${i}`)}
            {#if it.overlay}
              <OverlayCard design={it.overlay.design} panels={it.overlay.panels} looks={it.overlay.looks}>
                <div><Button size="sm" variant="outline" aria-label="Use {it.name} from {g.name}" disabled={full} onclick={() => void fromPack(it)}><Copy aria-hidden="true" /> Use this</Button></div>
              </OverlayCard>
            {:else}
              <li class="dz-box p-2.5"><span class="text-[13px] font-semibold">{it.name}</span><p class="text-destructive text-[12.5px]">It cannot be used: {it.error}</p></li>
            {/if}
          {/each}
        </ul>
      </section>
    {/each}

    <OverlaySourcesList ondesign={full ? undefined : fromPanel} />
  </div>
{/if}

<ImportDialog bind:open={importing} onimported={(r) => { const s = r.ids[0]; if (r.kind === 'overlay' && isOverlaySlot(s) && designer.data.overlayDesigns[s]) open(s, designer.data.overlayDesigns[s]!); }} />
<ShareDialog bind:file={share} what="this overlay" />
<OverlayDesignObs bind:design={inObs} {status} />
