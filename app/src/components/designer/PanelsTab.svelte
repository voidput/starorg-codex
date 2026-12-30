<script lang="ts">
  /**
   * Designer > Panels (docs/plans/specs/v2-panel-designer.md 4, 5.1): your panels (edit,
   * duplicate, share, delete with Undo), those of your content packs and the built-in ones (read-only: open to look, Duplicate
   * to edit), each drawn small with sample data; New panel and Import. Opening one shows the
   * panel editor in place of the list.
   */
  import Plus from '@lucide/svelte/icons/plus';
  import FileUp from '@lucide/svelte/icons/file-up';
  import Pencil from '@lucide/svelte/icons/pencil';
  import Copy from '@lucide/svelte/icons/copy';
  import Eye from '@lucide/svelte/icons/eye';
  import Share2 from '@lucide/svelte/icons/share-2';
  import Trash2 from '@lucide/svelte/icons/trash-2';
  import { Button } from '@/components/ui/button';
  import CustomPanel from './CustomPanel.svelte';
  import PanelEditor from './PanelEditor.svelte';
  import ImportDialog from './ImportDialog.svelte';
  import PackItems from './PackItems.svelte';
  import ShareDialog from './ShareDialog.svelte';
  import PanelOverlayDialog from './PanelOverlayDialog.svelte';
  import OverlaySourcesList from './OverlaySourcesList.svelte';
  import Cast from '@lucide/svelte/icons/cast';
  import { BUILTIN_PANELS, PANEL_GROUPS } from '@/lib/designer/builtins/index';
  import { BUILTIN_LOOKS } from '@/lib/designer/look';
  import type { Panel } from '@/lib/designer/panel';
  import { blankPanel, copyName } from '@/lib/designer/editor';
  import { overlaysUsing } from '@/lib/designer/overlayUse';
  import { designsOf, dropPanel, putPanel } from '@/lib/designer/layouts';
  import { exportPanel, type ShareFile } from '@/lib/designer/share';
  import { sampleValues } from '@/lib/designer/viewer';
  import { itemSource } from '@/lib/designer/packItems';
  import { designer } from '@/lib/designer/store.svelte';
  import { app } from '@/lib/stores/app.svelte';
  import { toast } from '@/lib/stores/toast.svelte';
  import { toContractError } from '@/lib/contract/client';

  let { initial = null }: { initial?: string | null } = $props();

  type Editing = { id: string | null; start: Panel; readonly: boolean; from: string; key: number };
  let editing = $state.raw<Editing | null>(null);
  let importing = $state(false);
  let share = $state<ShareFile | null>(null);
  let overlayFor = $state.raw<{ id: string | null; panel: Panel; from: string | null } | null>(null);
  let keySeq = 0;
  const sample = sampleValues('ship', 30);
  const onFoot = sampleValues('foot', 30);
  /** A built-in at its usual place on a 1920x1080 page, and how far it shrinks (or grows) into a 236 by 140 card. */
  function drawn(p: Panel): { w: number; h: number; fit: number } {
    const [w, h] = [p.size.default[0] * 80, p.size.default[1] * 90];
    // UI redesign: a small panel is drawn larger, so every card is filled the same way.
    return { w, h, fit: Math.min(2.4, 236 / w, 140 / h) };
  }

  const mine = $derived(Object.entries(designer.data.panels).map(([id, p]) => ({ id, panel: p.panel })));
  const names = $derived(mine.map((m) => m.panel.name));

  function open(id: string | null, start: Panel, readonly = false, from = 'built-in') {
    editing = { id, start, readonly, from, key: ++keySeq };
  }
  // A deep link (`?dedit=<id>`) opens a panel once loaded.
  let opened = false;
  $effect(() => {
    if (opened || !initial || !designer.loaded) return;
    opened = true;
    if (initial === 'new') open(null, blankPanel());
    else if (Object.hasOwn(designer.data.panels, initial)) open(initial, designer.data.panels[initial]!.panel);
    else if (Object.hasOwn(BUILTIN_PANELS, initial)) open(null, BUILTIN_PANELS[initial]!, true);
  });

  function duplicate(p: Panel) {
    open(null, { ...structuredClone(p), name: copyName(p.name, names) });
    toast('info', `${p.name} copied`, 'Edit it, then Save to keep it.');
  }

  async function remove(id: string, p: Panel) {
    const used = designsOf(designer.data).designs.filter((d) => d.pages.some((pg) => pg.panels.some((x) => x.panel === id))).length + overlaysUsing(designer.overlays, 'panel', id).length;
    try {
      await designer.change((l) => dropPanel(l, id));
      toast('info', `Deleted ${p.name}`, used ? `${used} ${used === 1 ? 'design shows' : 'designs show'} it as missing until you undo.` : 'Undo puts it back.', {
        label: 'Undo',
        run: () =>
          void designer
            .change((l) => putPanel(l, id, p))
            .then(() => toast('success', `${p.name} is back`))
            .catch((e) => toast('error', 'Not restored', toContractError(e).message)),
      });
    } catch (e) {
      toast('error', 'Not deleted', toContractError(e).message);
    }
  }
</script>

{#if editing}
  {#key editing.key}
    <PanelEditor
      id={editing.id}
      start={editing.start}
      readonly={editing.readonly}
      from={editing.from}
      onclose={() => (editing = null)}
      onsaved={() => {}}
      onduplicate={(p) => duplicate(p)}
    />
  {/key}
{:else}
  <div class="grid gap-5">
    <div class="flex flex-wrap items-center gap-2">
      <Button onclick={() => open(null, blankPanel())}><Plus aria-hidden="true" /> New panel</Button>
      <Button variant="outline" onclick={() => (importing = true)}><FileUp aria-hidden="true" /> Import…</Button>
      <p class="text-muted-foreground min-w-0 flex-1 text-[12.5px]">A panel is elements bound to live values, on its own 24 by 24 grid. Put panels on a screen design in Screens.</p>
    </div>

    <section aria-labelledby="dz-mine-h" class="grid gap-2">
      <h2 id="dz-mine-h" class="text-[15px] font-semibold">Your panels <span class="text-muted-foreground text-[12.5px] font-normal">({mine.length})</span></h2>
      {#if !mine.length}
        <p class="text-muted-foreground text-[13px]">None yet. Make one with New panel, or Duplicate a built-in one below and change it.</p>
      {:else}
        <ul class="grid grid-cols-[repeat(auto-fill,minmax(250px,1fr))] gap-3">
          {#each mine as m (m.id)}
            <li class="dz-box grid min-w-0 grid-cols-[minmax(0,1fr)] gap-2 p-2.5">
              <div class="h-[150px]" inert><CustomPanel panel={m.panel} look={BUILTIN_LOOKS.hud} {sample} input="pointer" preview /></div>
              <div class="flex items-center gap-1">
                <span class="min-w-0 flex-1 truncate text-[13px] font-semibold">{m.panel.name}</span>
                <Button size="icon-sm" variant="ghost" aria-label="Edit {m.panel.name}" onclick={() => open(m.id, m.panel)}><Pencil aria-hidden="true" /></Button>
                <Button size="icon-sm" variant="ghost" aria-label="Duplicate {m.panel.name}" onclick={() => duplicate(m.panel)}><Copy aria-hidden="true" /></Button>
                <Button size="icon-sm" variant="ghost" aria-label="Use {m.panel.name} as an overlay" onclick={() => (overlayFor = { id: m.id, panel: m.panel, from: null })}><Cast aria-hidden="true" /></Button>
                <Button size="icon-sm" variant="ghost" aria-label="Share {m.panel.name}" onclick={() => (share = exportPanel(m.panel, app.overview?.app_version ?? ''))}><Share2 aria-hidden="true" /></Button>
                <Button size="icon-sm" variant="ghost" aria-label="Delete {m.panel.name}" onclick={() => void remove(m.id, m.panel)}><Trash2 aria-hidden="true" /></Button>
              </div>
            </li>
          {/each}
        </ul>
      {/if}
    </section>

    <OverlaySourcesList />

    <PackItems
      kind="panel"
      {sample}
      onopen={(it) => it.panel && open(null, it.panel.panel, true, `from ${itemSource(it)}`)}
      onduplicate={(it) => it.panel && duplicate(it.panel.panel)}
      onoverlay={(it) => it.panel && (overlayFor = { id: null, panel: it.panel.panel, from: `from ${itemSource(it)}` })}
    />

    <section aria-labelledby="dz-built-h" class="grid gap-3">
      <h2 id="dz-built-h" class="text-[15px] font-semibold">Built-in panels <span class="text-muted-foreground text-[12.5px] font-normal">read-only: Duplicate to change one</span></h2>
      {#each PANEL_GROUPS as g (g.id)}
        <div class="grid gap-2" role="group" aria-labelledby="dz-built-{g.id}">
          <h3 id="dz-built-{g.id}" class="text-[13.5px] font-semibold">{g.label}</h3>
          <ul class="grid grid-cols-[repeat(auto-fill,minmax(260px,1fr))] gap-3">
            {#each Object.entries(g.panels) as [id, panel] (id)}
              {@const t = drawn(panel)}
              <li class="dz-box grid min-w-0 grid-cols-[minmax(0,1fr)] gap-2 p-2.5">
                <!-- Drawn as on a second monitor, shrunk into the card. -->
                <div class="grid h-[140px] place-items-center overflow-hidden" inert>
                  <div style:width="{t.w * t.fit}px" style:height="{t.h * t.fit}px">
                    <div class="origin-top-left" style:width="{t.w}px" style:height="{t.h}px" style:transform="scale({t.fit})"><CustomPanel {panel} look={BUILTIN_LOOKS.hud} sample={g.id === 'foot' ? onFoot : sample} input="pointer" preview scale={1.5} /></div>
                  </div>
                </div>
                <div class="flex items-center gap-1">
                  <span class="min-w-0 flex-1 truncate text-[13px] font-semibold">{panel.name}</span>
                  <Button size="icon-sm" variant="ghost" aria-label="Open {panel.name} (read-only)" onclick={() => open(null, panel, true)}><Eye aria-hidden="true" /></Button>
                  <Button size="sm" variant="outline" aria-label="Duplicate {panel.name}" onclick={() => duplicate(panel)}><Copy aria-hidden="true" /> Duplicate</Button>
                </div>
              </li>
            {/each}
          </ul>
        </div>
      {/each}
    </section>
  </div>
{/if}

<ImportDialog bind:open={importing} onimported={(r) => r.kind === 'panel' && r.ids[0] && designer.data.panels[r.ids[0]] && open(r.ids[0], designer.data.panels[r.ids[0]]!.panel)} />
<ShareDialog bind:file={share} what="this panel" />
{#if overlayFor}<PanelOverlayDialog bind:open={() => overlayFor !== null, (v) => !v && (overlayFor = null)} panelId={overlayFor.id} panel={overlayFor.panel} from={overlayFor.from} />{/if}
