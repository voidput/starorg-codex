<script lang="ts">
  /**
   * Designer > Panels (docs/plans/specs/v2-panel-designer.md 4, 5.1): your panels (edit,
   * duplicate, share, delete with Undo), those of your content packs and the built-in ones (read-only: open to look, Duplicate
   * to edit), each drawn small with sample data; New panel and Import. The cards are one list with
   * the editors' search, groups that fold, order and filters (lib/designer/partList.ts), all of them
   * remembered on this computer. Opening one shows the panel editor in place of the list.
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
  import PackItemCard from './PackItemCard.svelte';
  import PartListControls from './PartListControls.svelte';
  import WhenSeen from './WhenSeen.svelte';
  import ShareDialog from './ShareDialog.svelte';
  import PanelOverlayDialog from './PanelOverlayDialog.svelte';
  import OverlaySourcesList from './OverlaySourcesList.svelte';
  import Cast from '@lucide/svelte/icons/cast';
  import ChevronRight from '@lucide/svelte/icons/chevron-right';
  import { BUILTIN_PANELS, PANEL_GROUPS } from '@/lib/designer/builtins/index';
  import { BUILTIN_LOOKS } from '@/lib/designer/look';
  import type { Panel } from '@/lib/designer/panel';
  import { blankPanel, copyName } from '@/lib/designer/editor';
  import { overlaysUsing } from '@/lib/designer/overlayUse';
  import { designPanelRefs } from '@/lib/designer/designs';
  import { designsOf, dropPanel, putPanel } from '@/lib/designer/layouts';
  import { exportPanel, type ShareFile } from '@/lib/designer/share';
  import { sampleValues } from '@/lib/designer/viewer';
  import { itemFrom, itemSource, packGroups, type PackItem } from '@/lib/designer/packItems';
  import { sourceWords, viewParts, type Listed } from '@/lib/designer/partList';
  import { PartViewState } from '@/lib/designer/partView.svelte';
  import { topicFor } from '@/lib/designer/panelTopic';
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

  /** One card: `id` for your own, `pack` for a pack's, else a built-in one. A pack's file that does not read has no panel. */
  type Card = Listed & { ref: string; panel: Panel | null; id?: string; pack?: PackItem };
  const card = (ref: string, panel: Panel, from: string): Card => ({ ref, name: panel.name, from, panel, cells: panel.size.default, topic: topicFor(from === 'yours' ? null : ref, panel) });
  const builtin: readonly Card[] = PANEL_GROUPS.flatMap((g) => Object.entries(g.panels).map(([ref, panel]) => card(ref, panel, `built-in, ${g.label}`)));
  const packed = $derived(
    packGroups(designer.packItems, 'panel').flatMap((g) =>
      g.items.map((it): Card => {
        const from = `${itemFrom(it)}${it.local ? ' (local)' : ''}`;
        return it.panel ? { ...card(it.ref, it.panel.panel, from), name: it.name, pack: it } : { ref: it.ref, name: it.name, from, panel: null, pack: it };
      }),
    ),
  );
  const cards = $derived([...mine.map((m): Card => ({ ...card(m.id, m.panel, 'yours'), id: m.id })), ...packed, ...builtin]);
  const view = new PartViewState('panels');
  let query = $state('');
  let controls = $state<PartListControls | null>(null);
  const found = $derived(viewParts(cards, view.now, query));
  const unfolded = (id: string) => found.searching || !view.folded(id);
  const uid = $props.id();
  const under = (c: Card) => [sourceWords(c), c.cells ? c.cells.join('x') : ''].filter(Boolean).join(' · ');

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
    const used = designsOf(designer.data).designs.filter((d) => designPanelRefs(d).includes(id)).length + overlaysUsing(designer.overlays, 'panel', id).length;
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
      <p class="text-muted-foreground min-w-0 flex-1 text-[12.5px]">A panel is elements bound to live values, on its own 24 by 24 grid. Put panels on a screen design in Screens. Built-in panels and those of packs are read-only: Duplicate one to change it.</p>
    </div>

    <OverlaySourcesList />

    <div class="grid gap-3">
      <div class="pt-find bg-background py-2">
        <PartListControls bind:this={controls} bind:query list={cards} shown={found} {view} noun={['panel', 'panels']} filters wide />
      </div>
      {#if designer.packError}<p class="text-warning text-[12.5px]" role="status">The packs' and plugins' panels could not be read: {designer.packError}</p>{/if}
      {#if !mine.length && designer.loaded}<p class="text-muted-foreground text-[13px]">You have no panels of your own yet. Make one with New panel, or Duplicate a built-in one below and change it.</p>{/if}
      {#each found.groups as g, gi (g.id)}
        <section class="grid gap-2" aria-label={g.name || 'Panels'} data-group={g.id}>
          {#if g.name}
            <h2 class="m-0">
              <button
                type="button"
                class="pt-fold hover:bg-accent/50 focus-visible:ring-ring/60 -ml-1 flex w-full cursor-pointer items-center gap-1.5 rounded-md px-1 py-1 text-left text-[15px] font-semibold outline-none focus-visible:ring-2 aria-disabled:cursor-default aria-disabled:hover:bg-transparent"
                aria-expanded={unfolded(g.id)}
                aria-controls="{uid}-g{gi}"
                aria-disabled={found.searching || undefined}
                title={found.searching ? 'Open while searching' : undefined}
                onclick={() => !found.searching && view.fold(g.id)}
              >
                <ChevronRight class="pt-chev text-muted-foreground size-4 shrink-0" aria-hidden="true" />
                <span class="min-w-0 truncate">{g.name}</span>
                <span class="text-muted-foreground text-[12.5px] font-normal tabular-nums">{g.rows.length}</span>
              </button>
            </h2>
          {/if}
          <div id="{uid}-g{gi}" hidden={!!g.name && !unfolded(g.id)}>
            {#if !g.name || unfolded(g.id)}
              <ul class="grid grid-cols-[repeat(auto-fill,minmax(min(250px,100%),1fr))] gap-3">
                {#each g.rows as r (r.key)}
                  <li class="dz-box grid min-w-0 grid-cols-[minmax(0,1fr)] content-start gap-2 p-2.5" data-panel-card={r.it.ref}>
                    {#if r.it.pack}
                      <PackItemCard
                        it={r.it.pack}
                        from={r.it.pack.packName}
                        sub={under(r.it)}
                        {sample}
                        onopen={(it) => it.panel && open(null, it.panel.panel, true, `from ${itemSource(it)}`)}
                        onduplicate={(it) => it.panel && duplicate(it.panel.panel)}
                        onoverlay={(it) => it.panel && (overlayFor = { id: null, panel: it.panel.panel, from: `from ${itemSource(it)}` })}
                      />
                    {:else if r.it.panel}
                      {@render own(r.it, r.it.panel)}
                    {/if}
                  </li>
                {/each}
              </ul>
            {/if}
          </div>
        </section>
      {:else}
        <div class="grid justify-items-start gap-2 py-4 text-[13px]" data-parts-none>
          <p class="text-muted-foreground">{found.searching ? `No panel matches “${query.trim()}”${found.filtering ? ' with these filters' : ''}.` : 'The filters leave no panel.'}</p>
          <Button size="sm" variant="outline" onclick={() => controls?.clear()}>Show all panels</Button>
        </div>
      {/each}
    </div>
  </div>
{/if}

<!-- Yours, or a built-in one: drawn as on a second monitor, shrunk into the card. -->
{#snippet own(c: Card, panel: Panel)}
  {@const t = drawn(panel)}
  {#if c.id}
    <WhenSeen class="h-[150px]"><CustomPanel {panel} look={BUILTIN_LOOKS.hud} {sample} input="pointer" preview /></WhenSeen>
  {:else}
    <WhenSeen class="grid h-[150px] place-items-center overflow-hidden">
      <div style:width="{t.w * t.fit}px" style:height="{t.h * t.fit}px">
        <div class="origin-top-left" style:width="{t.w}px" style:height="{t.h}px" style:transform="scale({t.fit})"><CustomPanel {panel} look={BUILTIN_LOOKS.hud} sample={c.topic?.id === 'foot' ? onFoot : sample} input="pointer" preview scale={1.5} /></div>
      </div>
    </WhenSeen>
  {/if}
  <div class="flex items-center gap-1">
    <span class="min-w-0 flex-1">
      <span class="block truncate text-[13px] font-semibold">{panel.name}</span>
      <span class="text-muted-foreground block truncate text-[11.5px]">{under(c)}</span>
    </span>
    {#if c.id}
      {@const id = c.id}
      <Button size="icon-sm" variant="ghost" aria-label="Edit {panel.name}" onclick={() => open(id, panel)}><Pencil aria-hidden="true" /></Button>
      <Button size="icon-sm" variant="ghost" aria-label="Duplicate {panel.name}" onclick={() => duplicate(panel)}><Copy aria-hidden="true" /></Button>
      <Button size="icon-sm" variant="ghost" aria-label="Use {panel.name} as an overlay" onclick={() => (overlayFor = { id, panel, from: null })}><Cast aria-hidden="true" /></Button>
      <Button size="icon-sm" variant="ghost" aria-label="Share {panel.name}" onclick={() => (share = exportPanel(panel, app.overview?.app_version ?? ''))}><Share2 aria-hidden="true" /></Button>
      <Button size="icon-sm" variant="ghost" aria-label="Delete {panel.name}" onclick={() => void remove(id, panel)}><Trash2 aria-hidden="true" /></Button>
    {:else}
      <Button size="icon-sm" variant="ghost" aria-label="Open {panel.name} (read-only)" onclick={() => open(null, panel, true)}><Eye aria-hidden="true" /></Button>
      <Button size="sm" variant="outline" aria-label="Duplicate {panel.name}" onclick={() => duplicate(panel)}><Copy aria-hidden="true" /> Duplicate</Button>
    {/if}
  </div>
{/snippet}

<ImportDialog bind:open={importing} onimported={(r) => r.kind === 'panel' && r.ids[0] && designer.data.panels[r.ids[0]] && open(r.ids[0], designer.data.panels[r.ids[0]]!.panel)} />
<ShareDialog bind:file={share} what="this panel" />
{#if overlayFor}<PanelOverlayDialog bind:open={() => overlayFor !== null, (v) => !v && (overlayFor = null)} panelId={overlayFor.id} panel={overlayFor.panel} from={overlayFor.from} />{/if}

<style>
  .pt-fold {
    transition: background-color 120ms ease;
  }
  .pt-fold :global(.pt-chev) {
    transition: transform 120ms ease;
  }
  .pt-fold[aria-expanded='true'] :global(.pt-chev) {
    transform: rotate(90deg);
  }
  /* In view while the cards scroll, where that leaves the cards most of the height. */
  @media (min-width: 900px) and (min-height: 640px) {
    .pt-find {
      position: sticky;
      top: 0;
      z-index: 5;
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .pt-fold,
    .pt-fold :global(.pt-chev) {
      transition: none;
    }
  }
</style>
