<script lang="ts">
  /**
   * Share a panel, a look or a design (docs/plans/specs/v2-panel-designer.md 6; cockpit 8.1): the
   * file's text (`<name>.codexlayout.json`, the allowlisted copy: no author, no date, no screen's
   * input kind), saved as a file or copied, and a code for chat (`SCL1.`). The webview has no file
   * access: "Save as file" hands the text to the webview's download.
   *
   * A design that uses looks or panels of a content pack carries copies of them (their ids mean
   * nothing on another PC): the dialog names each pack, what is copied and its licence, and has
   * the choice to leave them out (`DesignShare`, lib/designer/packItems.ts).
   */
  import Copy from '@lucide/svelte/icons/copy';
  import Download from '@lucide/svelte/icons/download';
  import MessageSquareCode from '@lucide/svelte/icons/message-square-code';
  import * as Dialog from '@/components/ui/dialog';
  import { Button } from '@/components/ui/button';
  import { encodeShareCode, minify, type ShareFile } from '@/lib/designer/share';
  import { groupLabel, type DesignShare } from '@/lib/designer/packItems';
  import { toast } from '@/lib/stores/toast.svelte';

  let { file = $bindable(null), what }: { file: ShareFile | DesignShare | null; what: string } = $props();
  const uid = $props.id();
  let code = $state<string | null>(null);
  let tooLong = $state(false);
  let withPacks = $state(true);
  const packs = $derived(file && 'packs' in file ? file.packs : []);
  const sources = $derived(!packs.some((p) => p.plugin) ? 'content packs' : packs.every((p) => p.plugin) ? 'plugins' : 'content packs and plugins');
  /** What is shared: the file, or the one without the packs' items. */
  const out = $derived<ShareFile | null>(file && 'packs' in file && file.without && !withPacks ? file.without : file);

  async function copy(t: string, label: string) {
    try {
      await navigator.clipboard.writeText(t);
      toast('success', `${label} copied`);
    } catch {
      toast('error', 'Could not copy', 'Select the text and copy it by hand.');
    }
  }
  function save() {
    if (!out) return;
    const url = URL.createObjectURL(new Blob([out.text], { type: 'application/json' }));
    const a = Object.assign(document.createElement('a'), { href: url, download: out.fileName });
    a.click();
    // WebKitGTK shows nothing of its own when it saves a file.
    toast('info', `Saving ${out.fileName}`, 'It goes where your downloads go. If it is not there, use Copy text.');
    setTimeout(() => URL.revokeObjectURL(url), 1000);
  }
  async function makeCode() {
    if (!out) return;
    code = await encodeShareCode(minify(out));
    tooLong = code === null;
    if (code) await copy(code, 'Share code');
  }
</script>

<Dialog.Root bind:open={() => file !== null, (v) => !v && ((file = null), (code = null), (tooLong = false), (withPacks = true))}>
  <Dialog.Content class="sm:max-w-2xl">
    <Dialog.Header>
      <Dialog.Title>Share {what}</Dialog.Title>
      <Dialog.Description>A file or a code for a friend. It holds {what} only: no name of yours, no date, nothing about your screens. Importing it always asks first and never writes over anything.</Dialog.Description>
    </Dialog.Header>
    {#if out}
      {#if packs.length}
        <div class="grid gap-1.5 rounded-md border p-3 text-[12.5px]">
          <p class="font-medium">{withPacks ? `This file carries copies from ${sources}:` : `Left out, from ${sources}:`}</p>
          <ul class="grid list-disc gap-0.5 pl-5">
            {#each packs as p, i (i)}<li>{groupLabel(p)}{p.local ? ' (local)' : ''}, {p.license ? `licence ${p.license}` : 'no licence given'}: {p.items.join(', ')}</li>{/each}
          </ul>
          <p class="text-muted-foreground text-[12px]">{withPacks ? 'Whether you may pass them on is up to their licence; keeping to it is your responsibility.' : 'Their panels are taken off the pages, and the HUD look stands in for their looks.'}</p>
          <label class="flex items-start gap-2 pointer-coarse:min-h-11"><input type="checkbox" class="mt-0.5 size-4" bind:checked={withPacks} onchange={() => ((code = null), (tooLong = false))} /> <span>Include their looks and panels</span></label>
        </div>
      {/if}
      {#if out.problems}
        <div class="border-warning grid gap-1 rounded-md border p-3 text-[12.5px]" role="alert" data-share-problems>
          <p class="text-warning font-medium">Not all of this can be imported</p>
          {#each out.problems as p (p)}<p class="[overflow-wrap:anywhere]">{p}</p>{/each}
        </div>
      {/if}
      <p class="mono text-[12px]">{out.fileName}</p>
      <label for="{uid}-text" class="sr-only">File text</label>
      <textarea id="{uid}-text" readonly class="mono bg-background h-56 w-full resize-none rounded-md border p-2 text-[11.5px] outline-none focus-visible:ring-2 focus-visible:ring-ring/50">{out.text}</textarea>
      {#if tooLong}<p class="text-warning text-[12.5px]" role="status">Too big for a code: share the file instead.</p>{/if}
      {#if code}
        <label for="{uid}-code" class="text-[12px] font-medium">Share code ({code.length} characters)</label>
        <textarea id="{uid}-code" readonly class="mono bg-background h-20 w-full resize-none rounded-md border p-2 text-[11px] break-all outline-none focus-visible:ring-2 focus-visible:ring-ring/50">{code}</textarea>
      {/if}
    {/if}
    <Dialog.Footer class="flex-wrap">
      <Button variant="ghost" onclick={() => (file = null)}>Close</Button>
      <Button variant="outline" onclick={() => out && copy(out.text, 'File text')}><Copy aria-hidden="true" /> Copy text</Button>
      <Button variant="outline" onclick={() => void makeCode()}><MessageSquareCode aria-hidden="true" /> Copy code</Button>
      <Button onclick={save}><Download aria-hidden="true" /> Save as file</Button>
    </Dialog.Footer>
  </Dialog.Content>
</Dialog.Root>
