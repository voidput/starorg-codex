<script lang="ts">
  /**
   * Designer > Looks (docs/plans/specs/v2-panel-designer.md 5.2): the built-in looks (the
   * overlay's hud, dark and light, and four of our own; read-only, Duplicate to edit) and yours
   * (edit, duplicate, share, delete with Undo), and those of your content packs (read-only), each over a sample panel. A look styles display
   * surfaces only, never the app's own screens.
   */
  import Plus from '@lucide/svelte/icons/plus';
  import FileUp from '@lucide/svelte/icons/file-up';
  import Pencil from '@lucide/svelte/icons/pencil';
  import Copy from '@lucide/svelte/icons/copy';
  import Eye from '@lucide/svelte/icons/eye';
  import Share2 from '@lucide/svelte/icons/share-2';
  import Trash2 from '@lucide/svelte/icons/trash-2';
  import CircleAlert from '@lucide/svelte/icons/circle-alert';
  import { Button } from '@/components/ui/button';
  import LookEditor from './LookEditor.svelte';
  import LookPreview from './LookPreview.svelte';
  import ImportDialog from './ImportDialog.svelte';
  import PackItems from './PackItems.svelte';
  import ShareDialog from './ShareDialog.svelte';
  import { BUILTIN_LOOKS, BUILTIN_LOOK_IDS, LOOK_NOTES, isBuiltinLookId, checkLook, type Look } from '@/lib/designer/look';
  import { copyName } from '@/lib/designer/editor';
  import { overlaysUsing } from '@/lib/designer/overlayUse';
  import { designsOf, dropLook, putLook } from '@/lib/designer/layouts';
  import { exportLook, type ShareFile } from '@/lib/designer/share';
  import { sampleValues } from '@/lib/designer/viewer';
  import { itemSource } from '@/lib/designer/packItems';
  import { designer } from '@/lib/designer/store.svelte';
  import { app } from '@/lib/stores/app.svelte';
  import { toast } from '@/lib/stores/toast.svelte';
  import { toContractError } from '@/lib/contract/client';

  let { initial = null }: { initial?: string | null } = $props();

  type Editing = { id: string | null; start: Look; readonly: boolean; from: string; key: number };
  let editing = $state.raw<Editing | null>(null);
  let importing = $state(false);
  let share = $state<ShareFile | null>(null);
  let keySeq = 0;
  const sample = sampleValues('ship', 42);
  const mine = $derived(Object.entries(designer.data.looks).map(([id, look]) => ({ id, look })));
  const names = $derived(mine.map((m) => m.look.name));

  function open(id: string | null, start: Look, readonly = false, from = 'built-in') {
    editing = { id, start, readonly, from, key: ++keySeq };
  }
  let opened = false;
  $effect(() => {
    if (opened || !initial || !designer.loaded) return;
    opened = true;
    if (Object.hasOwn(designer.data.looks, initial)) open(initial, designer.data.looks[initial]!);
    else if (isBuiltinLookId(initial)) open(null, BUILTIN_LOOKS[initial]!, true);
  });

  function duplicate(l: Look) {
    open(null, { ...structuredClone(l), name: copyName(l.name, names) });
    toast('info', `${l.name} copied`, 'Change it, then Save to keep it.');
  }

  async function remove(id: string, l: Look) {
    const used = designsOf(designer.data).designs.filter((d) => d.hints.look === id || d.pages.some((p) => p.look === id)).length + overlaysUsing(designer.overlays, 'look', id).length;
    try {
      await designer.change((x) => dropLook(x, id));
      toast('info', `Deleted ${l.name}`, used ? `${used} ${used === 1 ? 'design falls' : 'designs fall'} back to the HUD look until you undo.` : 'Undo puts it back.', {
        label: 'Undo',
        run: () => void designer.change((x) => putLook(x, id, l)).then(() => toast('success', `${l.name} is back`)).catch((e) => toast('error', 'Not restored', toContractError(e).message)),
      });
    } catch (e) {
      toast('error', 'Not deleted', toContractError(e).message);
    }
  }
</script>

{#if editing}
  {#key editing.key}
    <LookEditor id={editing.id} start={editing.start} readonly={editing.readonly} from={editing.from} onclose={() => (editing = null)} onduplicate={duplicate} />
  {/key}
{:else}
  <div class="grid gap-5">
    <div class="flex flex-wrap items-center gap-2">
      <Button onclick={() => open(null, { ...structuredClone(BUILTIN_LOOKS.dark), name: copyName('My look', names) })}><Plus aria-hidden="true" /> New look</Button>
      <Button variant="outline" onclick={() => (importing = true)}><FileUp aria-hidden="true" /> Import…</Button>
      <p class="text-muted-foreground min-w-0 flex-1 text-[12.5px]">A look is how a screen design is drawn: colours, shapes, type, effects and frame. It never changes the app's own screens.</p>
    </div>

    <section aria-labelledby="dz-lmine-h" class="grid gap-2">
      <h2 id="dz-lmine-h" class="text-[15px] font-semibold">Your looks <span class="text-muted-foreground text-[12.5px] font-normal">({mine.length})</span></h2>
      {#if !mine.length}
        <p class="text-muted-foreground text-[13px]">None yet. Duplicate a built-in look below and change it, or start a new one.</p>
      {:else}
        <ul class="grid grid-cols-[repeat(auto-fill,minmax(280px,1fr))] gap-3">
          {#each mine as m (m.id)}
            <li class="dz-box grid min-w-0 grid-cols-[minmax(0,1fr)] gap-2 p-2.5">
              <LookPreview look={m.look} {sample} height={130} compact />
              <div class="flex items-center gap-1">
                <span class="min-w-0 flex-1 truncate text-[13px] font-semibold">{m.look.name}</span>
                {#if checkLook(m.look).length}<CircleAlert class="text-destructive size-4" aria-label="Fails a contrast check" />{/if}
                <Button size="icon-sm" variant="ghost" aria-label="Edit {m.look.name}" onclick={() => open(m.id, m.look)}><Pencil aria-hidden="true" /></Button>
                <Button size="icon-sm" variant="ghost" aria-label="Duplicate {m.look.name}" onclick={() => duplicate(m.look)}><Copy aria-hidden="true" /></Button>
                <Button size="icon-sm" variant="ghost" aria-label="Share {m.look.name}" onclick={() => (share = exportLook(m.look, app.overview?.app_version ?? ''))}><Share2 aria-hidden="true" /></Button>
                <Button size="icon-sm" variant="ghost" aria-label="Delete {m.look.name}" onclick={() => void remove(m.id, m.look)}><Trash2 aria-hidden="true" /></Button>
              </div>
            </li>
          {/each}
        </ul>
      {/if}
    </section>

    <PackItems kind="look" {sample} onopen={(it) => it.look && open(null, it.look.look, true, `from ${itemSource(it)}`)} onduplicate={(it) => it.look && duplicate(it.look.look)} />

    {#each [{ id: 'built', title: 'Built-in looks', keys: BUILTIN_LOOK_IDS.filter((k) => !k.startsWith('maker-')) }, { id: 'maker', title: 'Ship makers', keys: BUILTIN_LOOK_IDS.filter((k) => k.startsWith('maker-')) }] as g (g.id)}
      {#if g.keys.length}
        <section aria-labelledby="dz-l{g.id}-h" class="grid gap-2">
          <h2 id="dz-l{g.id}-h" class="text-[15px] font-semibold">{g.title} <span class="text-muted-foreground text-[12.5px] font-normal">read-only: Duplicate to change one</span></h2>
          <ul class="grid grid-cols-[repeat(auto-fill,minmax(280px,1fr))] gap-3">
            {#each g.keys as k (k)}
              {@const l = BUILTIN_LOOKS[k]!}
              <li class="dz-box grid min-w-0 grid-cols-[minmax(0,1fr)] gap-2 p-2.5">
                <LookPreview look={l} {sample} height={130} compact />
                <div class="flex items-center gap-1">
                  <span class="min-w-0 flex-1">
                    <span class="block truncate text-[13px] font-semibold">{l.name}</span>
                    <span class="text-muted-foreground block truncate text-[11.5px]">{LOOK_NOTES[k]}</span>
                  </span>
                  <Button size="icon-sm" variant="ghost" aria-label="Open {l.name} (read-only)" onclick={() => open(null, l, true)}><Eye aria-hidden="true" /></Button>
                  <Button size="sm" variant="outline" aria-label="Duplicate {l.name}" onclick={() => duplicate(l)}><Copy aria-hidden="true" /> Duplicate</Button>
                </div>
              </li>
            {/each}
          </ul>
        </section>
      {/if}
    {/each}
  </div>
{/if}

<ImportDialog bind:open={importing} onimported={(r) => r.kind === 'look' && r.ids[0] && designer.data.looks[r.ids[0]] && open(r.ids[0], designer.data.looks[r.ids[0]]!)} />
<ShareDialog bind:file={share} what="this look" />
