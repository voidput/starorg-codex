<script lang="ts">
  /**
   * Import a shared panel, look, design or overlay (docs/plans/specs/v2-panel-designer.md 6; cockpit 8.2):
   * a file (read through the File API, its size checked before it is read) or pasted text or
   * code. Nothing is saved until the preview is read and Import pressed. The preview lists what
   * it holds: every button as its label beside its real action (relabelled ones marked),
   * identity bindings by name, what needs a newer version, dangerous buttons removed (kept only
   * by hand: a button still asks every time, an indicator is held for 1 second first), contrast failures of a look. Import adds new items with
   * fresh ids and names no existing item has; it never writes over one and never turns on a gate.
   */
  import FileUp from '@lucide/svelte/icons/file-up';
  import CircleAlert from '@lucide/svelte/icons/circle-alert';
  import * as Dialog from '@/components/ui/dialog';
  import { Button } from '@/components/ui/button';
  import ImportItems from './ImportItems.svelte';
  import { FILE_MAX_BYTES, buildPreview, readShared, type ImportPreview } from '@/lib/designer/share';
  import { addImport } from '@/lib/designer/addImport';
  import { telemetryApi } from '@/lib/contract/telemetry';
  import { toContractError } from '@/lib/contract/client';
  import { toast } from '@/lib/stores/toast.svelte';

  let { open = $bindable(false), onimported }: { open: boolean; onimported?: (r: { kind: string; ids: string[] }) => void } = $props();

  const uid = $props.id();
  let text = $state('');
  let error = $state<string | null>(null);
  let doc = $state.raw<Record<string, unknown> | null>(null);
  let keep = $state(false);
  let busy = $state(false);
  let game = $state.raw<ReadonlySet<string> | null>(null);
  let fileInput = $state<HTMLInputElement | null>(null);

  $effect(() => {
    if (!open) return;
    let live = true;
    telemetryApi
      .actions()
      .then((a) => live && (game = a.actions.length ? new Set(a.actions.map((x) => x.action_name)) : null))
      .catch(() => live && (game = null));
    return () => {
      live = false;
    };
  });

  const built = $derived(doc ? buildPreview(doc, { keepDangerous: keep, gameActions: game }) : null);
  const preview = $derived<ImportPreview | null>(built && built.ok ? built.preview : null);
  const problem = $derived(error ?? (built && !built.ok ? built.error : null));
  const removedCount = $derived(preview ? preview.panels.reduce((n, p) => n + p.removed.length, 0) : 0);
  const dangerKept = $derived(preview ? preview.panels.reduce((n, p) => n + p.buttons.filter((b) => b.dangerous).length, 0) : 0);

  function reset() {
    text = '';
    error = null;
    doc = null;
    keep = false;
  }

  async function read(t: string) {
    error = null;
    doc = null;
    const r = await readShared(t);
    if (!r.ok) error = r.error;
    else doc = r.doc;
  }

  async function pickFile(e: Event) {
    const f = (e.currentTarget as HTMLInputElement).files?.[0];
    (e.currentTarget as HTMLInputElement).value = '';
    if (!f) return;
    // The size cap before anything is read.
    if (f.size > FILE_MAX_BYTES) {
      error = `${f.name} is larger than ${FILE_MAX_BYTES / 1024} KB.`;
      doc = null;
      return;
    }
    text = '';
    await read(await f.text());
  }

  async function doImport() {
    const p = preview;
    if (!p) return;
    busy = true;
    try {
      const res = await addImport(p);
      const what = res.design ? `design ${res.design.name}` : res.overlay ? `overlay ${res.overlay.name}` : res.panels[0] ? `panel ${res.panels[0].panel.name}` : `look ${res.looks[0]?.look.name}`;
      toast('success', `Imported ${what}`, 'Added as new: nothing was written over.');
      onimported?.({ kind: p.kind, ids: res.design ? [res.design.id] : res.overlay ? [res.overlay.id] : [...res.panels.map((x) => x.id), ...res.looks.map((x) => x.id)] });
      open = false;
      reset();
    } catch (e) {
      toast('error', 'Not imported', e instanceof Error && !('code' in e) ? e.message : toContractError(e).message);
    } finally {
      busy = false;
    }
  }
</script>

<Dialog.Root bind:open onOpenChange={(o) => !o && reset()}>
  <Dialog.Content class="sm:max-w-2xl">
    <Dialog.Header>
      <Dialog.Title>Import a panel, look, design or overlay</Dialog.Title>
      <Dialog.Description>From a file or a pasted code. You see what it holds before anything is saved; it is added as new and never writes over yours.</Dialog.Description>
    </Dialog.Header>

    <div class="flex flex-wrap items-center gap-2">
      <input bind:this={fileInput} id="{uid}-file" type="file" accept=".json,application/json" class="sr-only" onchange={pickFile} />
      <Button variant="outline" onclick={() => fileInput?.click()}><FileUp aria-hidden="true" /> Choose a file…</Button>
      <span class="text-muted-foreground text-[12px]">or paste below ({FILE_MAX_BYTES / 1024} KB at most)</span>
    </div>
    <label for="{uid}-text" class="sr-only">Pasted code or file text</label>
    <textarea id="{uid}-text" class="mono bg-background h-24 w-full resize-none rounded-md border p-2 text-[11.5px] outline-none focus-visible:ring-2 focus-visible:ring-ring/50" placeholder="SCL1.… or the file's text" bind:value={text}></textarea>
    <div><Button variant="outline" size="sm" disabled={!text.trim()} onclick={() => void read(text)}>Read it</Button></div>

    {#if problem}
      <p class="text-destructive flex items-start gap-1.5 text-[13px]" role="alert"><CircleAlert class="mt-0.5 size-4 shrink-0" aria-hidden="true" /> {problem}</p>
    {/if}

    {#if preview}
      <!-- It scrolls: the arrow keys need it in the tab order. -->
      <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
      <section class="focus-visible:ring-ring/60 grid max-h-[45dvh] gap-3 overflow-y-auto rounded-md border p-3 outline-none focus-visible:ring-2" tabindex="0" aria-label="What it holds">
        <div>
          <h3 class="text-[14px] font-semibold">{preview.kind === 'mfd' ? 'Design' : preview.kind === 'overlay' ? 'Overlay' : preview.kind === 'panel' ? 'Panel' : 'Look'}: {preview.name}</h3>
          <p class="text-muted-foreground text-[12px]">
            {#if preview.app}Made with version {preview.app}. {/if}{#if preview.madeFor}Made for {preview.madeFor === 'view' ? 'a view-only screen' : `${preview.madeFor} screens`}: that changes nothing here.{/if}
          </p>
        </div>
        {#if preview.design}
          <div>
            <h4 class="text-[12.5px] font-semibold">Pages</h4>
            <ul class="text-[12.5px]">
              {#each preview.design.pages as pg, i (i)}<li><span class="font-medium">{pg.name}</span>: {pg.panels.join(', ') || 'empty'}</li>{/each}
            </ul>
            {#if preview.design.missing.length}<p class="text-warning text-[12px]">Needs a newer version: {preview.design.missing.join(', ')} (drawn as missing).</p>{/if}
          </div>
        {/if}
        {#if preview.overlay}
          {@const o = preview.overlay}
          <div>
            <p class="text-[12.5px]">A stream overlay, {o.design.w} by {o.design.h} pixels. CrimeStat and alert sounds are off until you turn them on.</p>
            <ul class="text-[12.5px]">
              {#each o.pages as pg, i (i)}<li><span class="font-medium">{pg.name}</span>: {pg.parts.join(', ') || 'empty'}</li>{/each}
            </ul>
            {#if o.missing.length}<p class="text-warning text-[12px]">Needs a newer version: {o.missing.join(', ')} (draws nothing).</p>{/if}
            {#if o.issues.length}<p class="text-muted-foreground text-[12px]">Left out or changed: {o.issues.map((x) => x.what).join('; ')}</p>{/if}
          </div>
        {/if}
        <ImportItems panels={preview.panels} looks={preview.looks} />
        {#if preview.unreadable.length}<p class="text-muted-foreground text-[12px]">Left out: {preview.unreadable.join('; ')}</p>{/if}
      </section>
      {#if removedCount || dangerKept}
        <label class="flex items-start gap-2 text-[12.5px]">
          <input type="checkbox" class="mt-0.5 size-4" bind:checked={keep} />
          <span>Keep the dangerous ones (a button asks every time, naming the real action; an indicator has to be held for 1 second first).</span>
        </label>
      {/if}
    {/if}

    <Dialog.Footer>
      <Button variant="ghost" onclick={() => (open = false)}>Cancel</Button>
      <Button disabled={!preview || busy} onclick={() => void doImport()}>{busy ? 'Importing…' : 'Import as new'}</Button>
    </Dialog.Footer>
  </Dialog.Content>
</Dialog.Root>
