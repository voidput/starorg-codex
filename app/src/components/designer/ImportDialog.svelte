<script lang="ts">
  /**
   * Import a shared panel, look or design (docs/plans/specs/v2-panel-designer.md 6; cockpit 8.2):
   * a file (read through the File API, its size checked before it is read) or pasted text or
   * code. Nothing is saved until the preview is read and Import pressed. The preview lists what
   * it holds: every button as its label beside its real action (relabelled ones marked),
   * identity bindings by name, what needs a newer version, dangerous buttons removed (kept only
   * by hand: they still ask every time), contrast failures of a look. Import adds new items with
   * fresh ids and names no existing item has; it never writes over one and never turns on a gate.
   */
  import FileUp from '@lucide/svelte/icons/file-up';
  import TriangleAlert from '@lucide/svelte/icons/triangle-alert';
  import CircleAlert from '@lucide/svelte/icons/circle-alert';
  import * as Dialog from '@/components/ui/dialog';
  import { Button } from '@/components/ui/button';
  import { FILE_MAX_BYTES, applyImport, buildPreview, readShared, type ImportPreview } from '@/lib/designer/share';
  import { designsOf, lookIdsInUse, panelIdsInUse, putDesign, putLook, putPanel, type LayoutsParts } from '@/lib/designer/layouts';
  import { designer } from '@/lib/designer/store.svelte';
  import { signalWords } from '@/lib/designer/catalog';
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
      const l = designer.data;
      const res = applyImport(p, {
        panelIds: panelIdsInUse(l),
        lookIds: lookIdsInUse(l),
        designIds: designsOf(l).designs.map((d) => d.id),
        panelNames: Object.values(l.panels).map((x) => x.panel.name),
        lookNames: Object.values(l.looks).map((x) => x.name),
        designNames: designsOf(l).designs.map((d) => d.name),
      });
      if (res.design && designsOf(l).designs.length + designsOf(l).others.length >= 16) throw new Error('You have 16 designs: delete one to import another.');
      await designer.change((cur) => {
        let next: LayoutsParts = cur;
        for (const x of res.panels) next = putPanel(next, x.id, x.panel);
        for (const x of res.looks) next = putLook(next, x.id, x.look);
        if (res.design) next = putDesign(next, res.design);
        return next;
      });
      const what = res.design ? `design ${res.design.name}` : res.panels[0] ? `panel ${res.panels[0].panel.name}` : `look ${res.looks[0]?.look.name}`;
      toast('success', `Imported ${what}`, 'Added as new: nothing was written over.');
      onimported?.({ kind: p.kind, ids: res.design ? [res.design.id] : [...res.panels.map((x) => x.id), ...res.looks.map((x) => x.id)] });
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
      <Dialog.Title>Import a panel, look or design</Dialog.Title>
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
      <section class="grid max-h-[45dvh] gap-3 overflow-y-auto rounded-md border p-3" aria-label="What it holds">
        <div>
          <h3 class="text-[14px] font-semibold">{preview.kind === 'mfd' ? 'Design' : preview.kind === 'panel' ? 'Panel' : 'Look'}: {preview.name}</h3>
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
        {#each preview.panels as p (p.index)}
          <div class="grid gap-1 border-t pt-2">
            <h4 class="text-[12.5px] font-semibold">Panel: {p.name}</h4>
            {#if p.buttons.length}
              <p class="text-muted-foreground text-[11.5px]">Buttons: what each shows, and the action it really presses.</p>
              <ul class="grid gap-0.5 text-[12.5px]">
                {#each p.buttons as b (b.path)}
                  <li class="flex flex-wrap items-center gap-1.5">
                    <span>"{b.label}":</span>
                    <span class="font-semibold">{b.actionName}</span>
                    <span class="mono text-muted-foreground text-[11px]">{b.action}</span>
                    {#if b.relabelled}<span class="text-warning rounded border border-current px-1 text-[10.5px] font-semibold">RELABELLED</span>{/if}
                    {#if b.dangerous}<span class="text-destructive rounded border border-current px-1 text-[10.5px] font-semibold">DANGEROUS: ASKS EVERY TIME</span>{/if}
                    {#if p.unlisted.includes(b.action)}<span class="text-muted-foreground text-[11px]">(the game does not list it now: shown disabled)</span>{/if}
                  </li>
                {/each}
              </ul>
            {/if}
            {#if p.removed.length}
              <p class="text-destructive flex items-start gap-1.5 text-[12.5px]"><TriangleAlert class="mt-0.5 size-3.5 shrink-0" aria-hidden="true" /> Removed dangerous buttons: {p.removed.map((b) => `"${b.label}" → ${b.actionName}`).join('; ')}</p>
            {/if}
            {#if p.identity.length}
              <p class="text-[12.5px]">Binds who you are: {p.identity.filter((x) => x.signal).map((x) => signalWords(x.signal)).join(', ')}. These read "Not shown here" on every screen.</p>
            {/if}
            {#if p.newer.length}
              <p class="text-warning text-[12.5px]">Needs a newer version: {p.newer.map((n) => (n.what === 'more' ? `${n.count} more` : n.name)).join(', ')}.</p>
            {/if}
            {#if p.issues.length}<p class="text-muted-foreground text-[12px]">{p.issues.length} parts were not valid and were left out or adjusted.</p>{/if}
            {#if !p.buttons.length && !p.removed.length && !p.identity.length && !p.newer.length && !p.issues.length}<p class="text-success text-[12.5px]">{p.panel.elements.length} elements. No buttons, nothing about who you are, nothing that needs a newer version.</p>{/if}
          </div>
        {/each}
        {#each preview.looks as l (l.index)}
          <div class="grid gap-1 border-t pt-2">
            <h4 class="text-[12.5px] font-semibold">Look: {l.name}</h4>
            {#if l.failures.length}
              <ul class="text-warning text-[12.5px]">
                {#each l.failures as f, i (i)}
                  <li>{f.kind === 'contrast' ? `${f.fg} on ${f.bg}: ${f.ratio}:1, needs ${f.need}:1` : f.kind === 'tones' ? `${f.a} and ${f.b} too alike (${f.distance}, needs ${f.need})` : `surface ${Math.round(f.alpha * 100)} % opaque, needs ${Math.round(f.need * 100)} %`}</li>
                {/each}
              </ul>
              <p class="text-muted-foreground text-[11.5px]">It imports as it is; it cannot be saved from the look editor until these are fixed.</p>
            {:else}
              <p class="text-success text-[12.5px]">Contrast and tones pass.</p>
            {/if}
          </div>
        {/each}
        {#if preview.unreadable.length}<p class="text-muted-foreground text-[12px]">Left out: {preview.unreadable.join('; ')}</p>{/if}
      </section>
      {#if removedCount || dangerKept}
        <label class="flex items-start gap-2 text-[12.5px]">
          <input type="checkbox" class="mt-0.5 size-4" bind:checked={keep} />
          <span>Keep the dangerous buttons (they still ask every time, naming the real action).</span>
        </label>
      {/if}
    {/if}

    <Dialog.Footer>
      <Button variant="ghost" onclick={() => (open = false)}>Cancel</Button>
      <Button disabled={!preview || busy} onclick={() => void doImport()}>{busy ? 'Importing…' : 'Import as new'}</Button>
    </Dialog.Footer>
  </Dialog.Content>
</Dialog.Root>
