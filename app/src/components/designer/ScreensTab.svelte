<script lang="ts">
  /**
   * Designer > Screens (docs/plans/specs/v2-panel-designer.md 5.4): your screen designs, each a
   * named set of pages for one screen (a second monitor either way up, a wide strip, a tablet, a
   * phone), with its shape, the input kind it is made for and its look. New, edit, duplicate for
   * another screen, share, delete with Undo, view live.
   */
  import Plus from '@lucide/svelte/icons/plus';
  import FileUp from '@lucide/svelte/icons/file-up';
  import Pencil from '@lucide/svelte/icons/pencil';
  import Copy from '@lucide/svelte/icons/copy';
  import Share2 from '@lucide/svelte/icons/share-2';
  import Trash2 from '@lucide/svelte/icons/trash-2';
  import Play from '@lucide/svelte/icons/play';
  import { Button } from '@/components/ui/button';
  import { Input } from '@/components/ui/input';
  import * as Dialog from '@/components/ui/dialog';
  import Segmented from '@/components/common/Segmented.svelte';
  import DesignEditor from './DesignEditor.svelte';
  import DesignPage from './DesignPage.svelte';
  import ImportDialog from './ImportDialog.svelte';
  import ReadyMade from './ReadyMade.svelte';
  import ShareDialog from './ShareDialog.svelte';
  import { MAX_DESIGNS, SHAPE_LABEL, SHAPE_SIZE, duplicateDesign, newDesign, type Design } from '@/lib/designer/designs';
  import { INPUT_KINDS, SHAPES, type InputKind, type Shape } from '@/lib/designer/shapes';
  import { lookThere, missingLabel, shareDesign, withPackNames, type DesignShare } from '@/lib/designer/packItems';
  import LookOptions from './LookOptions.svelte';
  import { MAX_NAME } from '@/lib/designer/panel';
  import { copyName, freshId } from '@/lib/designer/editor';
  import { designsOf, dropDesign, putDesign } from '@/lib/designer/layouts';
  import { lookFor, panelFor, sampleValues, VIEW_DESIGN_KEY } from '@/lib/designer/viewer';
  import { designer } from '@/lib/designer/store.svelte';
  import { app } from '@/lib/stores/app.svelte';
  import { toast } from '@/lib/stores/toast.svelte';
  import { toContractError } from '@/lib/contract/client';

  let { initial = null }: { initial?: string | null } = $props();

  const uid = $props.id();
  type Editing = { id: string | null; start: Design; key: number };
  let editing = $state.raw<Editing | null>(null);
  let importing = $state(false);
  let share = $state.raw<DesignShare | null>(null);
  let creating = $state(false);
  let nName = $state('');
  let nShape = $state<Shape>('wide');
  let nInput = $state<InputKind>('touch');
  let nLook = $state('hud');
  let keySeq = 0;
  const sample = sampleValues('ship', 40);
  const all = $derived(designsOf(designer.data));
  const designs = $derived(all.designs);
  const full = $derived(all.designs.length + all.others.length >= MAX_DESIGNS);
  const panelOf = (ref: string) => panelFor(ref, designer.panels);
  /** The card preview's scale: the shape's representative size into 260 by 160. */
  const fit = (s: Shape) => Math.min(260 / SHAPE_SIZE[s][0], 160 / SHAPE_SIZE[s][1]);
  const sel = 'border-input bg-background h-8 w-full rounded-md border px-2 text-[12.5px] outline-none focus-visible:ring-2 focus-visible:ring-ring/50';

  function open(id: string | null, start: Design) {
    editing = { id, start, key: ++keySeq };
  }
  let opened = false;
  $effect(() => {
    if (opened || !initial || !designer.loaded) return;
    opened = true;
    const d = designs.find((x) => x.id === initial);
    if (d) open(d.id, d);
  });

  function create() {
    const d = newDesign(freshId('design', designs.map((x) => x.id)), nName.trim().slice(0, MAX_NAME) || copyName('My screen', designs.map((x) => x.name)), nShape, nLook, nInput);
    creating = false;
    open(null, withPackNames(d, designer.packItems));
  }
  function duplicate(d: Design) {
    open(null, duplicateDesign(d, freshId('design', designs.map((x) => x.id)), copyName(d.name, designs.map((x) => x.name))));
  }
  async function remove(d: Design) {
    try {
      await designer.change((l) => dropDesign(l, d.id));
      toast('info', `Deleted ${d.name}`, 'Undo puts it back.', {
        label: 'Undo',
        run: () => void designer.change((l) => putDesign(l, d)).then(() => toast('success', `${d.name} is back`)).catch((e) => toast('error', 'Not restored', toContractError(e).message)),
      });
    } catch (e) {
      toast('error', 'Not deleted', toContractError(e).message);
    }
  }
  function view(d: Design) {
    try {
      localStorage.setItem(VIEW_DESIGN_KEY('main'), d.id);
    } catch {
      /* storage blocked */
    }
    app.go('tele-view');
  }
</script>

{#if editing}
  {#key editing.key}
    <DesignEditor id={editing.id} start={editing.start} onclose={() => (editing = null)} onduplicated={(c) => open(null, c)} />
  {/key}
{:else}
  <div class="grid gap-5">
    <div class="flex flex-wrap items-center gap-2">
      <Button disabled={full} onclick={() => ((nName = copyName('My screen', designs.map((x) => x.name))), (creating = true))}><Plus aria-hidden="true" /> New design</Button>
      <Button variant="outline" disabled={full} onclick={() => (importing = true)}><FileUp aria-hidden="true" /> Import…</Button>
      <p class="text-muted-foreground min-w-0 flex-1 text-[12.5px]">A design is the pages one screen shows: a second monitor, a wide touch strip, a tablet or a phone. Each keeps an arrangement per screen shape, so it moves between screens without being rebuilt.{full ? ' You have 16: delete one to add another.' : ''}</p>
    </div>

    {#if !designs.length}
      <p class="text-muted-foreground text-[13px]">No design of your own yet. Open or duplicate a ready-made one below, or start with New design: pick the screen it is for, then place panels on its pages.</p>
    {:else}
      <ul class="grid grid-cols-[repeat(auto-fill,minmax(300px,1fr))] gap-3">
        {#each designs as d (d.id)}
          <li class="dz-box grid min-w-0 grid-cols-[minmax(0,1fr)] gap-2 p-2.5">
            <div class="dz-frame mx-auto" style:width="{SHAPE_SIZE[d.hints.shape][0] * fit(d.hints.shape)}px" style:height="{SHAPE_SIZE[d.hints.shape][1] * fit(d.hints.shape)}px">
              <div class="origin-top-left" inert style:width="{SHAPE_SIZE[d.hints.shape][0]}px" style:height="{SHAPE_SIZE[d.hints.shape][1]}px" style:transform="scale({fit(d.hints.shape)})">
                <DesignPage page={d.pages[0]!} look={lookFor(d.pages[0]!.look ?? d.hints.look, designer.looks)} {panelOf} {sample} shape={d.hints.shape} input="pointer" gap={8} preview missing={(r) => missingLabel(d, r)} />
              </div>
            </div>
            <div class="min-w-0">
              <h3 class="truncate text-[13.5px] font-semibold">{d.name}</h3>
              <p class="text-muted-foreground text-[11.5px]">{SHAPE_LABEL[d.hints.shape]} · made for {d.made_for ?? 'pointer'} · {lookThere(d.hints.look, designer.looks) ? lookFor(d.hints.look, designer.looks).name : missingLabel(d, d.hints.look)} · {d.pages.length} {d.pages.length === 1 ? 'page' : 'pages'}</p>
            </div>
            <div class="flex flex-wrap items-center gap-1">
              <Button size="sm" variant="outline" onclick={() => open(d.id, d)}><Pencil aria-hidden="true" /> Edit</Button>
              <Button size="sm" variant="outline" onclick={() => view(d)}><Play aria-hidden="true" /> View live</Button>
              <span class="flex-1"></span>
              <Button size="icon-sm" variant="ghost" aria-label="Duplicate {d.name}" disabled={full} onclick={() => duplicate(d)}><Copy aria-hidden="true" /></Button>
              <Button size="icon-sm" variant="ghost" aria-label="Share {d.name}" onclick={() => (share = shareDesign(d, app.overview?.app_version ?? '', designer.data.panels, designer.data.looks, designer.packItems))}><Share2 aria-hidden="true" /></Button>
              <Button size="icon-sm" variant="ghost" aria-label="Delete {d.name}" onclick={() => void remove(d)}><Trash2 aria-hidden="true" /></Button>
            </div>
          </li>
        {/each}
      </ul>
    {/if}

    <ReadyMade {full} onopen={view} onduplicate={duplicate} />
  </div>
{/if}

<Dialog.Root bind:open={creating}>
  <Dialog.Content class="sm:max-w-md">
    <Dialog.Header>
      <Dialog.Title>New screen design</Dialog.Title>
      <Dialog.Description>Pick the screen it is for. You can show it on any screen later; each keeps its own arrangement.</Dialog.Description>
    </Dialog.Header>
    <div class="grid gap-1">
      <label for="{uid}-n" class="text-[12px] font-medium">Name</label>
      <Input id="{uid}-n" bind:value={nName} maxlength={MAX_NAME} />
    </div>
    <div class="grid gap-1">
      <label for="{uid}-s" class="text-[12px] font-medium">Screen shape</label>
      <select id="{uid}-s" class={sel} bind:value={nShape}>
        {#each SHAPES as s (s)}<option value={s}>{SHAPE_LABEL[s]}</option>{/each}
      </select>
    </div>
    <div class="grid gap-1">
      <span class="text-[12px] font-medium">Made for</span>
      <Segmented ariaLabel="Made for" size="sm" bind:value={nInput} options={INPUT_KINDS.map((k) => ({ id: k, label: k === 'view' ? 'View only' : k[0]!.toUpperCase() + k.slice(1) }))} />
    </div>
    <div class="grid gap-1">
      <label for="{uid}-l" class="text-[12px] font-medium">Look</label>
      <select id="{uid}-l" class={sel} bind:value={nLook}>
        <LookOptions current={nLook} />
      </select>
    </div>
    <Dialog.Footer>
      <Button variant="ghost" onclick={() => (creating = false)}>Cancel</Button>
      <Button onclick={create}>Create</Button>
    </Dialog.Footer>
  </Dialog.Content>
</Dialog.Root>

<ImportDialog bind:open={importing} onimported={(r) => { if (r.kind === 'mfd') { const d = designs.find((x) => x.id === r.ids[0]); if (d) open(d.id, d); } }} />
<ShareDialog bind:file={share} what="this design" />
