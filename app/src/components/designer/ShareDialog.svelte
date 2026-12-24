<script lang="ts">
  /**
   * Share a panel, a look or a design (docs/plans/specs/v2-panel-designer.md 6; cockpit 8.1): the
   * file's text (`<name>.codexlayout.json`, the allowlisted copy: no author, no date, no screen's
   * input kind), saved as a file or copied, and a code for chat (`SCL1.`). The webview has no file
   * access: "Save as file" hands the text to the webview's download.
   */
  import Copy from '@lucide/svelte/icons/copy';
  import Download from '@lucide/svelte/icons/download';
  import MessageSquareCode from '@lucide/svelte/icons/message-square-code';
  import * as Dialog from '@/components/ui/dialog';
  import { Button } from '@/components/ui/button';
  import { encodeShareCode, minify, type ShareFile } from '@/lib/designer/share';
  import { toast } from '@/lib/stores/toast.svelte';

  let { file = $bindable(null), what }: { file: ShareFile | null; what: string } = $props();
  const uid = $props.id();
  let code = $state<string | null>(null);
  let tooLong = $state(false);

  async function copy(t: string, label: string) {
    try {
      await navigator.clipboard.writeText(t);
      toast('success', `${label} copied`);
    } catch {
      toast('error', 'Could not copy', 'Select the text and copy it by hand.');
    }
  }
  function save() {
    if (!file) return;
    const url = URL.createObjectURL(new Blob([file.text], { type: 'application/json' }));
    const a = Object.assign(document.createElement('a'), { href: url, download: file.fileName });
    a.click();
    setTimeout(() => URL.revokeObjectURL(url), 1000);
  }
  async function makeCode() {
    if (!file) return;
    code = await encodeShareCode(minify(file));
    tooLong = code === null;
    if (code) await copy(code, 'Share code');
  }
</script>

<Dialog.Root bind:open={() => file !== null, (v) => !v && ((file = null), (code = null), (tooLong = false))}>
  <Dialog.Content class="sm:max-w-2xl">
    <Dialog.Header>
      <Dialog.Title>Share {what}</Dialog.Title>
      <Dialog.Description>A file or a code for a friend. It holds the {what} only: no name of yours, no date, nothing about your screens. Importing it always asks first and never writes over anything.</Dialog.Description>
    </Dialog.Header>
    {#if file}
      <p class="mono text-[12px]">{file.fileName}</p>
      <label for="{uid}-text" class="sr-only">File text</label>
      <textarea id="{uid}-text" readonly class="mono bg-background h-56 w-full resize-none rounded-md border p-2 text-[11.5px] outline-none focus-visible:ring-2 focus-visible:ring-ring/50">{file.text}</textarea>
      {#if tooLong}<p class="text-warning text-[12.5px]" role="status">Too big for a code: share the file instead.</p>{/if}
      {#if code}
        <label for="{uid}-code" class="text-[12px] font-medium">Share code ({code.length} characters)</label>
        <textarea id="{uid}-code" readonly class="mono bg-background h-20 w-full resize-none rounded-md border p-2 text-[11px] break-all outline-none focus-visible:ring-2 focus-visible:ring-ring/50">{code}</textarea>
      {/if}
    {/if}
    <Dialog.Footer class="flex-wrap">
      <Button variant="ghost" onclick={() => (file = null)}>Close</Button>
      <Button variant="outline" onclick={() => file && copy(file.text, 'File text')}><Copy aria-hidden="true" /> Copy text</Button>
      <Button variant="outline" onclick={() => void makeCode()}><MessageSquareCode aria-hidden="true" /> Copy code</Button>
      <Button onclick={save}><Download aria-hidden="true" /> Save as file</Button>
    </Dialog.Footer>
  </Dialog.Content>
</Dialog.Root>
